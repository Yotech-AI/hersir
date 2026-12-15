# Every coding CLI: the plan

HT-77, research. Written 15 December 2026 on main at `f423c227`. No code changed.

Marks: **[V]** verified, with where (a file and line of this repository, a command run on this computer, or a primary
source from the list in section 10); **[I]** my judgement. Sources are named `[S-…]` and listed at the end.

## 1. Summary

- All six CLIs on the new site can run without a screen, stream their answer and put their permission questions to
  another program. Five do it over one open protocol, ACP: OpenCode, Grok Build, Muse Code, Antigravity and Gemini CLI.
  Codex does it over its own `codex app-server`. Claude Code keeps what Hersir has.
- Recommended: one shared adapter with three "wires": Claude Code's stream (there), ACP (new, one piece of code for five
  CLIs and any Other that speaks it) and Codex's app server (new). The CLIs' print modes can't answer a question, so the
  chat can't be built on them (A2).
- A6 changes most: the Chief and the Coordinators run on every kind, and a Codex run can ask.
- Gemini CLI was replaced by Antigravity on 18 June 2026: keep the kind, put no work of its own in it (Jefsev's choice).
  Other stays for cards, and an Other that speaks ACP can run the chat too.
- Found on the way: Codex 0.175.0 deprecated `-c key=value`, which every Codex run of Hersir is built from; OpenCode
  allows everything by default, has no sandbox, and has a background service that Hersir's runs stay out of.
- Nine cards: two for the adapter, one per CLI, one for the screens, one for Codex's card runs. Grok Build, Muse Code and
  Antigravity aren't installed here: their facts are from their docs, and their cards start from a recording Jefsev makes.

## 2. The project now

Hersir is a desktop app (Tauri 2, React and TypeScript, Rust crates, local SQLite) in which local coding CLIs work
cards on a board, and a Chief and a Coordinator per project answer in the chat. Core logic is in `crates/`, `src-tauri/`
is a thin adapter, the UI talks to it through `src/api.ts` (`AGENTS.md`). Tests: `cargo test --workspace`, `npm test`,
`scripts/ui-test.sh`; they use fake CLIs only.

### What the chat, the board checks and the card runs use today

| Run | Where it is built | CLI | What it reads from the CLI |
| --- | --- | --- | --- |
| A chat answer of the Chief or a Coordinator | `src-tauri/src/chat.rs:2393` (`attempt_once`), arguments from `own_setup` at `chat.rs:2373` | Claude Code only (`chat_problem`, `crates/gizai-core/src/clis.rs:207`) | Text as it is written, tool calls with id and input, tool results, the session id, the status of Hersir's MCP server, context tokens, usage limits, permission questions, messages taken in during an answer (`crates/gizai-agents/src/chat_stream.rs:10`) |
| A board check | `chat.rs:3121` | Claude Code only | The same stream, never resumed (`no_session_persistence`); a question is denied at once |
| The Chief's heartbeat, and its look at an agent's question | `chat.rs:3336`, `chat.rs:3620` | Claude Code only (`chat.rs:3275`) | The same |
| A card's run | `crates/gizai-agents/src/cli.rs:175` (`task_exec`), started in `src-tauri/src/runs.rs` | Claude Code, Codex, Gemini, Other (`cli.rs:14`) | `RunEvent`s (`crates/gizai-agents/src/stream.rs:7`): init, text, tool use, tool result, result, refused, limits, permission question |

- **[V]** Every run of the Chief and the Coordinators gets one MCP server from Hersir: `hersir`, a stdio program (the
  `hersir-mcp` shim) with two environment values, the socket and the turn's token (`chat.rs:2347-2357`). Claude Code
  names its tools `mcp__hersir__<tool>` (`crates/gizai-agents/src/mcp_run.rs:18`). The chat counts on that name in four
  places (`chat.rs:320`, `1876`, `2549`, `2980`): a tool with any other name is "from outside Hersir" (HT-18).
- **[V]** A card's run gets no MCP server from Hersir (`runs.rs:1535`, `mcp_servers: vec![]` at `runs.rs:1612`). Its only
  way back is the `HERSIR_RESULT` line that ends its last message. A card's run needs much less from a CLI than the chat.
- **[V]** One process per turn: Hersir starts the CLI, writes the prompt, reads lines until the result, and the CLI ends
  (`crates/gizai-agents/src/process.rs:545`). The pipeline is one-way today: a parser turns lines into events
  (`LineParser`, `process.rs:426`), and only two fixed things are written back, both in Claude Code's own format: the
  answer to a permission question (`process.rs:76`) and a message during an answer (`process.rs:160`).

### What is Claude Code's own in today's code

- **[V]** The command line: `ClaudeArgs` (`crates/gizai-agents/src/claude.rs:13`).
- **[V]** The model list: Claude Code's `initialize` control request (`crates/gizai-agents/src/models.rs:55`).
- **[V]** Usage limits: Claude Code's `rate_limit_event` line and the text of a failed answer
  (`crates/gizai-core/src/limits.rs:5-14`, `chat_stream.rs:320`). Codex's are read from its session log after a card's
  run (`limits.rs:10`).
- **[V]** A11: `RENEW_AFTER_MS` and `RENEW_AT_PERCENT` (`crates/gizai-core/src/chat.rs:1693-1696`). The 60% needs the
  session's context tokens and the model's window, which Claude Code's stream gives (`chat_stream.rs:22-26`); without
  them Hersir takes 200,000 or a million (`chat.rs:2678`). The handover itself is Hersir's own text, put in front of the
  new session's first message (`chat.rs:2117`): it works on any CLI.

### What the other kinds get today (card runs only)

- **[V]** Codex: `codex exec --json … -`, the prompt on stdin, resumed with `codex exec resume … <session>`; approval
  `never`, sandbox `workspace-write` with network, web search by the agent's switch, all set with `-c key=value`
  (`cli.rs:226-264`). Its text arrives per finished message (`cli.rs:729`).
- **[V]** Gemini: `gemini --output-format stream-json --skip-trust --extensions none --allowed-mcp-server-names <none>
  --approval-mode auto_edit` (`cli.rs:432-451`); its own system settings file per run (`cli.rs:334`); no run in a
  worktree with a `.gemini` folder (`cli.rs:268`).
- **[V]** Other: your own arguments with `{prompt}` and `{model}`, output read as plain text, no session to resume
  (`cli.rs:46`, `cli.rs:483`, `cli.rs:892`). OpenCode, Cursor Agent and Crush are offered as Other with ready arguments
  (`src-tauri/src/clis.rs:227-233`).
- **[V]** Effort levels: Claude Code and Codex only (`clis.rs:212`); Codex's list in the code is minimal, low, medium,
  high, xhigh (`clis.rs:16`, `src/lib/clis.ts:24`).

### Where a kind is named (what a new kind touches)

**[V]** A CLI's kind is a string in the `clis` setting (JSON), not a database column: a new kind needs no migration
(`crates/gizai-core/src/clis.rs:14-17`, `:93`). It is named in `gizai-core/src/clis.rs` (`KINDS`, `efforts`,
`chat_problem`), `gizai-agents/src/cli.rs` (`Kind`, `Parser`), `gizai-agents/src/run_env.rs:21-27` (the keys a run may
keep), `gizai-agents/src/tool_catalog.rs`, `gizai-agents/src/prompt.rs:386-447` ("How this run works"),
`src/types.ts:184`, `src/lib/clis.ts:10-26`, `src/components/CliSettings.tsx`, `src-tauri/src/clis.rs:227` (`KNOWN`) and
`docs/features/cli.md` (lines 17-18 say the Chief's and the Coordinators' line is a Claude Code account).

"The chat runs on Claude Code only" is pinned by tests in `crates/gizai-core/tests/it/`: `chat_runs_on_test.rs:81`,
`ht65_chief_pill_test.rs:141`, `ht59_coordinators_pill_test.rs:225`, `questions_test.rs:182`.

### The tests' fake CLIs

**[V]** `crates/gizai-agents/tests/fake-cli.sh` stands in for Codex, Gemini and Other (`FAKE_KIND`).
`fake-claude-chat.py` stands in for Claude Code in the chat: it starts the real `hersir-mcp` shim from the MCP config and
calls its tools. `fake-claude-ask.cjs` asks permission questions and runs with node on every system.

## 3. What was checked on this computer

All of it with `HOME`, `CODEX_HOME`, `CLAUDE_CONFIG_DIR` and the `XDG_*` folders set to a scratch folder in the run's
temp folder, without a login and without sending a prompt.

| CLI | Version here | What was run |
| --- | --- | --- |
| Claude Code | 2.1.341 | `claude --version`; the rest is Hersir's own code |
| Codex CLI | 0.175.0 | `--help` of `codex`, `exec`, `exec resume`, `app-server`, `login`, `mcp add`; `codex login status`; `codex app-server generate-json-schema`; on `codex app-server`: `initialize`, `account/read`, `model/list`, `account/rateLimits/read`, and a `thread/start` with an MCP server in its `config` (no turn started); each `-c` key Hersir passes, with `login status` |
| OpenCode | 2.5.1 | `--help` of `opencode`, `run`, `acp`, `serve`, `auth list`, `mcp add`; `opencode auth list --format json --standalone`; an ACP `initialize` on `opencode acp` |
| Gemini CLI | 0.65.0 (mise's copy, no default set) | `--help`; an ACP `initialize` on `gemini --acp` |
| Grok Build, Muse Code, Antigravity | not installed | nothing: their docs only |

What that showed is in the tables below, marked **[V here]**.

## 4. Each CLI's abilities

What Hersir needs is the same list for each:

1. **Login**: how you sign in, and how Hersir sees it works.
2. **Start and read**: the command, how the prompt goes in, text as it is written, tool calls and results, the result.
3. **Sessions**: resume, and a fresh one with a handover (A11).
4. **MCP**: Hersir's own server for one run without writing your settings, and your own servers.
5. **Permissions and sandbox**: questions that can be answered, or how a run that can't ask stays safe.
6. **Your own settings** (A3).
7. **Models and effort**.
8. **Tokens, cost, limits**.
9. **What can't be done.**

### 4.1 Claude Code (the measure), version 2.1.341

| Need | Can it | How | Source |
| --- | --- | --- | --- |
| Login | yes | Your Claude account or an API key, in Claude Code itself. Hersir sees a missing login in the answer: a synthetic "Not logged in" message | `chat_stream.rs:102` [V] |
| Start and read | yes | `claude -p --output-format stream-json --input-format stream-json --include-partial-messages`; the prompt as a user line on stdin; text deltas, `tool_use`, `tool_result`, a `result` line | `claude.rs:13`, `chat_stream.rs:63` [V] |
| Sessions | yes | `--session-id <uuid>` (Hersir picks it), `--resume <id>`; the handover is Hersir's | `claude.rs:24`, `chat.rs:2117` [V] |
| MCP | yes | `--mcp-config <file>` for the run, beside your own servers; tools `mcp__hersir__<tool>`; `--allowedTools=mcp__hersir` | `chat.rs:2355-2362` [V] |
| Permissions | yes | `--permission-prompt-tool stdio`: a `control_request` per question, answered on stdin; Always allow sends the question's own suggestions back | `process.rs:63-83` [V] |
| Your settings | yes | A chat turn starts as when you type `claude`; a card's run adds `--setting-sources user,project,local` | `claude.rs:63-72` [V] |
| Models, effort | yes | The `initialize` control request lists them with their effort levels; `--model`, `--effort` | `models.rs:55` [V] |
| Tokens, cost, limits | yes | The result line's usage and `total_cost_usd`; `modelUsage.contextWindow`; `rate_limit_event` | `chat_stream.rs:131-148` [V] |
| Can't | nothing | | |

### 4.2 Codex CLI, version 0.175.0 here (0.177.4 current)

| Need | Can it | How | Source |
| --- | --- | --- | --- |
| Login | yes | `codex login` (ChatGPT account), `--with-api-key`, `--device-auth`; kept in `$CODEX_HOME/auth.json` or the system keyring. `codex login status` exits 0 with a login; without one it prints "Not logged in" and exits 1. On the app server, `account/read` answers `{"account":null,"requiresOpenaiAuth":true}` | [V here], [S-C3] |
| Start and read, one shot | partly | `codex exec --json [-m] [-s] [-C] [--add-dir] -` with the prompt on stdin: `thread.started`, `item.started/completed`, `turn.completed`. Text comes per finished message: `exec` filters the deltas out | [V here], [S-C8], `cli.rs:686` [V] |
| Start and read, with text as written | yes | `codex app-server` (JSON-RPC on stdio, one object per line, without the `"jsonrpc"` field): `initialize`, `initialized`, `thread/start`, `turn/start`; notifications `item/agentMessage/delta`, `item/started`, `item/completed`, `item/commandExecution/outputDelta`, `turn/completed` | [V here: its own schema, 294 files], [S-C5] |
| Sessions | yes | `codex exec resume <id>`; on the app server `thread/resume`, `thread/fork`, `ephemeral: true` for a session that isn't kept, `thread/compact/start`. Kept under `$CODEX_HOME/sessions` | [V here], [S-C1] |
| MCP | yes | `[mcp_servers.<name>]` in `config.toml`, `codex mcp add`. **For one session: `thread/start`'s `config: {"mcp_servers": {…}}`.** Tried here without a login: the thread started and Codex reported the server as "starting" (`mcpServer/startupStatus/updated`). A server's tools can be set to need no question (`default_tools_approval_mode`). An MCP call is an item with `server` and `tool` | [V here], [S-C4], `cli.rs:705` [V] |
| Permissions | yes, on the app server only | The server asks: `item/commandExecution/requestApproval`, `item/fileChange/requestApproval`, `item/permissions/requestApproval`, `mcpServer/elicitation/request`. Answers: `accept`, `acceptForSession`, `acceptWithExecpolicyAmendment`, `decline`, `cancel`. `approvalPolicy`: `on-request`, `never` or a granular object (the docs call `untrusted` unsupported and `on-failure` deprecated). `codex exec` refuses every question: "command execution approval is not supported in exec mode" | [V here], [S-C5], [S-C9] |
| Sandbox | yes | read-only, workspace-write, danger-full-access (`-s` on `exec`, `sandbox` on `thread/start`); Seatbelt on macOS, bwrap and seccomp on Linux, its own on Windows. `--full-auto` is no longer supported | [V here], [S-C6] |
| Your settings | yes | `$CODEX_HOME/config.toml`, a profile file (`-p <name>`), `--ignore-user-config`, `--ignore-rules`. A project's `.codex/config.toml`, hooks and rules load only for a project you trusted. `baseInstructions` and `developerInstructions` on `thread/start` for Hersir's own instructions | [V here], [S-C7] |
| Models, effort | yes | `model/list` answers without a login: gpt-6.2-sol (default in 0.175.0), gpt-6.2-astra, gpt-6.1-terra, gpt-6.1-sol, gpt-6-astra, gpt-6-sol, gpt-6-luna, gpt-5.6-sol, gpt-5.6-terra, gpt-5.6-luna, gpt-5.5, each with its own effort levels (low, medium, high, xhigh, max, and for most ultra). `turn/start` takes `model` and `effort` | [V here] |
| Tokens, cost, limits | partly | `thread/tokenUsage/updated` with `last`, `total` and `modelContextWindow`; `account/rateLimits/read` and `account/rateLimits/updated` with `primary` and `secondary` windows (`usedPercent`, `resetsAt`). A limit that is hit ends the turn as failed with `usageLimitExceeded` (an open issue says it sometimes comes as "other", with the reset time only in the text). No cost in money | [V here], [S-C5], [S-C10] |
| Can't | | Ask a question or stream text in `codex exec`. Give a cost. **`-c key=value` is deprecated since 0.175.0** ("Deprecated. Override a legacy configuration key."): it takes only a frozen list of old keys. Every key Hersir passes today (`cli.rs:236-257`) is still on that list (tried here: each is accepted, a made-up key is refused), so Codex runs work now, but no new setting can go in that way. `codex mcp-server` is gone | [V here], [S-C2], [S-C11] |

The app server is marked experimental: OpenAI's command reference says it is "primarily for development and debugging and
may change without notice" [S-C2]. Against that: it is what Codex's own editor extension and OpenAI's Python SDK talk to
[S-C12], the `codex-acp` adapter is built on it too [S-C13], and each version can print its own schema
(`codex app-server generate-json-schema`). OpenAI's TypeScript SDK wraps `codex exec`, so it has no text as written and no
questions either [S-C12].

### 4.3 OpenCode, version 2.5.1

| Need | Can it | How | Source |
| --- | --- | --- | --- |
| Login | yes | `opencode auth login [provider]`, in a terminal: OpenAI (a key or a ChatGPT plan), GitHub Copilot, OpenCode Go, local models, Bedrock, Vertex, OpenRouter and more, or a provider's key in the environment. Kept in `opencode.db`. `opencode auth list --format json --standalone` answers `[]` without one (tried here), else each provider with its connections | [V here], [S-O2] |
| Start and read, one shot | partly | `opencode run --standalone --format json [--model provider/model#variant] [--session <id>] [--agent] [--auto] <message>`. Whole parts, no text as written; a call that would ask is refused ("This non-interactive run cannot ask the user for permission"), or approved with `--auto` | [V here], [S-O3] |
| Start and read, with questions | yes | `opencode acp`: ACP version 1 on stdio, with **a private server of its own**. Its `initialize` answered here: `loadSession`, MCP over http (not sse), sessions with `resume`, `fork`, `list`, `close`, `delete` and `additionalDirectories`, one way to sign in ("Run `opencode auth login` in the terminal"), and no system prompt ability. Text comes as `agent_message_chunk`, tools as `tool_call` and `tool_call_update` | [V here], [S-O4] |
| Sessions | yes | Ids like `ses_…`; `--session <id>` continues it, or makes it; `--continue`, `--fork`; over ACP `session/load` and `session/resume`; kept in `opencode.db` under `$XDG_DATA_HOME/opencode` | [V here], [S-O3] |
| MCP | yes | `mcp.servers.<name>` in `opencode.json`, `opencode mcp add`. For one run: ACP's `session/new` `mcpServers` (stdio or http), or the variable `OPENCODE_CONFIG_CONTENT`. Tools are named `<server>_<tool>`: Hersir's are `hersir_<tool>` | [V here], [S-O4], [S-O5] |
| Permissions | yes, over ACP | The options are once, always and reject ("always" only when it can be saved). **Its default is to allow everything** but reading `.env` files: it asks only what your own `permissions` list says to ask | [S-O4], [S-O6] |
| Sandbox | no | "`shell` runs with the host user's filesystem, process, and network authority" | [S-O6] |
| Your settings | yes | `~/.config/opencode/opencode.json`, and a project's own `opencode.json` or `.opencode/` (`OPENCODE_DISABLE_PROJECT_CONFIG=1` leaves that out). It reads `AGENTS.md`, and `CLAUDE.md` when there is none. No system prompt over ACP: Hersir's instructions go in `OPENCODE_CONFIG_CONTENT` (`instructions`), or in front of the first prompt | [S-O1], [S-O7] |
| Models, effort | yes | `opencode models`; `provider/model#variant`; over ACP the session's `model`, `effort` and `mode` options | [V here], [S-O4] |
| Tokens, cost, limits | partly | Tokens and a cost in dollars per step; over ACP `usage_update` with `used`, `size` and `cost`. Plan limits only for OpenCode's own Go plan | [S-O4], [S-O8] |
| Can't | | Ask or stream in `opencode run`. Sandbox anything. Report a ChatGPT or Claude plan's limits. **OpenCode 2 runs a background service** (`opencode serve --service`; one runs here on 127.0.0.1:49374): `run`, `auth` and the rest join it, with your own sessions, unless they get `--standalone`. With another home folder and without it, `auth list` tried to start a second service on the same port and failed (seen here). `opencode acp` isn't touched by this: it started its own server in the scratch home, and your service was left alone | [V here], [S-O1] |

OpenCode 2 changed most names of version 1 (`permission` → `permissions`, `mcp.<name>` → `mcp.servers.<name>`, the
`auth.json` file → the database, `@opencode-ai/sdk` → `@opencode/client`) [S-O9]. One of its providers, "Claude Agent",
runs your local `claude` program inside OpenCode: for Hersir that is a circle, and nothing to build on.

### 4.4 Grok Build, version 2.0.21 (docs), 1.0.112 (the open repository)

| Need | Can it | How | Source |
| --- | --- | --- | --- |
| Login | yes | `grok login`, `grok login --device-auth`, `XAI_API_KEY`; kept in `~/.grok/auth.json`. No status command: ACP's `initialize` lists `xai.api_key` and `cached_token`, and `-p` exits 1 without a login | [S-G1], [S-G3] |
| Start and read, one shot | partly | `grok -p "<prompt>" --cwd <dir> --output-format plain\|json\|streaming-json`. Stdin isn't read as the prompt. The stream's event shapes are only in the 1.x repository | [S-G1], [S-G3] |
| Start and read, with questions | yes | `grok agent stdio`: ACP, protocol version 1 | [S-G1], [S-A2] |
| Sessions | yes | `-r/--resume <id>`, `-c`, `-s <uuid>` for a new one, `--fork-session`; kept in `~/.grok/sessions/` | [S-G2] |
| MCP | partly | `grok mcp add`, `[mcp_servers.<name>]` in `~/.grok/config.toml`; no `--mcp-config` flag. Per run through ACP's `session/new`. The model calls MCP tools through `search_tool` and `use_tool`, so Hersir's tool's name is inside the call's input | [S-G4], [S-G3] |
| Permissions | yes, over ACP | ACP asks "when the session is not always-approve". In `-p` a question is answered Cancelled. `--permission-mode dontAsk\|acceptEdits\|auto\|bypassPermissions`, `--allow`, `--deny` | [S-G5], [S-G3] |
| Sandbox | yes, off by default | `--sandbox workspace\|read-only\|strict`, Landlock on Linux, Seatbelt on macOS; Windows not said | [S-G6] |
| Your settings | yes | `~/.grok`, moved with `GROK_HOME`; reads `AGENTS.md` and `CLAUDE.md`. **It reads Claude Code's settings too** (MCP servers from `~/.claude.json`, hooks and permissions from `.claude/settings.json`) unless `[compat.claude]` turns that off. A project's config needs folder trust | [S-G7] |
| Models, effort | yes | `-m`, `grok models` (grok-build, grok-4.7, grok-4.6, grok-4.5); `--effort` | [S-G2] |
| Tokens, cost, limits | partly | Tokens in the result; `total_cost_usd` only with an API key; no limits outside its own screen | [S-G3] |
| Can't | | Answer a question in `-p`. Report limits. The docs say 2.x "runs a new, improved version" of the harness: the shapes of 2.x are not verified | [S-G1] |

### 4.5 Muse Code (Meta), version 1.4.28

| Need | Can it | How | Source |
| --- | --- | --- | --- |
| Login | yes | Browser sign-in or a key (`muse login`, `META_API_KEY`). No status command found; a turn without a login fails with `authRequired` | [S-M1], [S-M3] |
| Start and read, one shot | partly | `muse exec "<prompt>" --workspace <dir> --json`. Meta documents no schema for its JSON lines | [S-M2] |
| Start and read, with questions | yes | `muse acp` (ACP version 1, on by default since 1.4.16, called experimental): streamed answers and reasoning, permission dialogs, sessions, MCP servers passed by the client. Also `muse serve`, Meta's own protocol (MSP), richer and before 1.0 | [S-M4], [S-M3] |
| Sessions | yes | `muse exec --session-id <uuid>`; over ACP list, load and resume | [S-M2], [S-M4] |
| MCP | yes | `~/.config/muse/settings.json` (`mcpServers`); tools `mcp__<server>__<tool>`; per run over ACP or MSP ("added only to this session runtime") | [S-M5], [S-M3] |
| Permissions | yes | Profiles Ask me, Auto-review (default: a model decides), Unrestricted, Read-only; over ACP a question per call | [S-M6], [S-M4] |
| Sandbox | yes | Seatbelt, bundled bubblewrap, a Windows sandbox; MCP tools and hooks run outside it | [S-M6] |
| Your settings | yes | `$XDG_CONFIG_HOME/muse`; reads `AGENTS.md` and `CLAUDE.md`, and the skills in `~/.claude/skills` and `$CODEX_HOME/skills` | [S-M2] |
| Models, effort | yes | `--model` (muse-spark-1.2 default, 1.3, 1.1, muse-wonder-1.0, muse-ember-1.0/1.1), `muse exec --list-models`; `--reasoning-effort minimal…ultra` | [S-M2], [S-M7] |
| Tokens, cost, limits | partly | Tokens per turn; limits over MSP's `usage/read` (experimental); no cost in money | [S-M3] |
| Can't | | Over ACP: an API key login (account only), and it refuses `--yolo` and `--approval-mode`. Whether it works in the Netherlands is not confirmed. The CLI's licence isn't stated | [S-M4], [S-M8] |

### 4.6 Antigravity (Google), CLI `agy` version 1.5.30

| Need | Can it | How | Source |
| --- | --- | --- | --- |
| Login | yes | `agy login`, `agy login --no-browser`; **`agy login --status` exits 0 signed in, 1 not**; or a Gemini API key in its settings. Tokens are in the system keyring (on Linux a Secret Service must run) | [S-AG2], [S-AG3] |
| Start and read, one shot | partly | `agy -p "<prompt>" --output-format stream-json`: `init`, `step_update` with `text_delta`, `result`. A question nobody can answer is soft-denied: the run goes on and exits 0 | [S-AG1] |
| Start and read, with questions | yes | `agy acp` (since 1.5.0, ACP version 1): a question pauses the turn until it is answered | [S-AG4] |
| Sessions | yes | `--conversation <id>`, `--continue`; over ACP `session/load` | [S-AG5], [S-AG4] |
| MCP | partly | `~/.gemini/config/mcp_config.json`, `agy mcp add`; tools `mcp_<server>_<tool>`. No flag for one run: over ACP only ("client-configured ACP MCP servers", 1.5.26) | [S-AG6], [S-AG7] |
| Permissions | yes, over ACP | Rules allow, ask, deny in its settings; `--mode`; `--sandbox` | [S-AG8] |
| Your settings | partly | `~/.gemini/antigravity-cli/settings.json`; `--settings '<json>'` for one session. No variable to move its folder was found; no flag for a system prompt (rules go in `AGENTS.md`) | [S-AG9] |
| Models, effort | yes | `agy models`, `--model`, `--effort low\|medium\|high\|xhigh\|max` | [S-AG10] |
| Tokens, cost, limits | partly | Tokens in `result`; `agy usage --json`; no cost | [S-AG1] |
| Can't | | Answer a question in `-p`. Take a system prompt by flag. Its ACP page names few methods: `session/new` with MCP servers and `session/request_permission` need a recording to confirm. Closed source, a release almost every working day | [S-AG4] |

Google's terms allow this use by name: "running the unmodified Antigravity harness through its supported interfaces",
with a third-party UI "(e.g., via agent client protocol)" and "using the Antigravity CLI in headless mode". They forbid
using its login tokens in other software [S-AG11].

### 4.7 Gemini CLI, version 0.65.0 here, 0.73.0 current

| Need | Can it | How | Source |
| --- | --- | --- | --- |
| Login | partly | **Since 18 June 2026 a Google login works only for Gemini Code Assist Standard or Enterprise.** Otherwise `GEMINI_API_KEY` or Vertex AI | [S-GE1], [S-GE2] |
| Start and read, one shot | yes | `gemini -p … --output-format stream-json`: what Hersir reads today | `cli.rs:785` [V], [V here] |
| Start and read, with questions | yes | `gemini --acp`. Its `initialize` here answered protocol version 1, `loadSession: true`, MCP over http and sse, and four ways to sign in | [V here] |
| Sessions | yes | `--resume`, `--session-id`; over ACP `session/load` | [V here] |
| MCP | yes | `mcpServers` in its settings; over ACP `session/new` adds the client's servers "into that session only" | [S-GE3] |
| Permissions | yes, over ACP | Allow once, allow always, reject. Headless, "ask" becomes deny | [S-GE3], [S-GE4] |
| Your settings | yes | `~/.gemini`, moved with `GEMINI_CLI_HOME` | [S-GE5] |
| Models, effort | partly | `-m`; no effort flag. "Not optimized for Gemini 4" | [S-GE1] |
| Tokens, cost, limits | partly | Tokens; no cost; a quota error as HTTP 429 | [S-GE3] |
| Can't | | Sign in with a free, Pro or Ultra Google plan. `--allowed-tools`, which Hersir passes (`cli.rs:443`), is marked deprecated in 0.65.0 | [V here] |

### 4.8 The shared protocol: ACP, version 1 (schema 1.38.0 of 11 December 2026)

**[V]** From its schema [S-A1]:

- The client sends `initialize`, `authenticate`, `auth/status`, `session/new`, `session/load`, `session/resume`,
  `session/prompt`, `session/cancel`, `session/set_config_option`, `session/close`, `session/delete`.
- `session/new` takes `cwd`, `mcpServers` (stdio with command, args and env; http; sse), `additionalDirectories` and
  `systemPrompt` (append or override, only when the agent says it takes one). It answers the `sessionId` and the
  `configOptions`, each with a category: `model`, `mode`, `thought_level`, `speed`.
- The agent sends `session/update`: `agent_message_chunk` (text as written), `agent_thought_chunk`, `tool_call` and
  `tool_call_update` (id, name, title, kind, status, raw input and output), `plan`, `usage_update` (tokens in context,
  the window's size, a cost), `compaction_update`, `notice`.
- The agent asks `session/request_permission` with the tool call and its options, each of a kind: `allow_once`,
  `allow_always`, `reject_once`, `reject_always`. The client answers the chosen option, or `cancelled`.
- `session/prompt` answers with a stop reason: `end_turn`, `max_tokens`, `max_turn_requests`, `refusal`, `cancelled`.
- `auth/status` says `authenticated`, `unauthenticated`, `not_required` or `unknown` (stable since autumn 2026; not
  every agent has it yet).
- Limits ("quota pools") are still unstable in the schema: not to count on.

Its own list of agents [S-A2] has Codex CLI (through the `codex-acp` adapter), Gemini CLI (`gemini --acp`), Grok Build
(`grok agent stdio`), OpenCode (`opencode acp`) and Claude (through an adapter); also Cursor, GitHub Copilot CLI, Kiro,
Goose, Qwen Code and some fifty more. Muse Code and Antigravity aren't on the list, but their own docs describe
`muse acp` and `agy acp`. The one "Muse" entry there is an unofficial project.

### 4.9 What each run needs from Hersir, per CLI

| CLI | The chat (Chief, Coordinators) | Board checks, heartbeat, a look at a question | A card's run |
| --- | --- | --- | --- |
| Claude Code | Nothing new: it moves onto the shared adapter unchanged | Nothing new | Nothing new |
| Codex | The app-server wire: `thread/start` or `thread/resume` with Hersir's server in `config`, `developerInstructions`, `approvalPolicy: on-request`; questions to the chat; limits and context from its notifications; models from `model/list` | The same with `ephemeral: true`; every question answered `decline` at once | Today's `codex exec` stays at first (A6). A later card moves it to the app server, which also ends the use of `-c` |
| OpenCode | The ACP wire with the preset `opencode acp` (its own private server, so your background service is left alone); Hersir's instructions through `OPENCODE_CONFIG_CONTENT` or in front of the first prompt; Hersir's tools read as `hersir_<tool>`; the login check with `--standalone` | The same; a question answered with reject at once | The ACP wire too: no `opencode run` parser is built |
| Grok Build | The ACP wire with `grok agent stdio`; Hersir's tool's name read from `use_tool`'s input; `authenticate` with the cached login | The same | The ACP wire |
| Muse Code | The ACP wire with `muse acp` | The same | The ACP wire |
| Antigravity | The ACP wire with `agy acp`; Hersir's instructions in front of the session's first message when it takes no system prompt; `agy login --status` | The same | The ACP wire |
| Gemini CLI | The ACP wire with `gemini --acp` (if it stays, see 5.1) | The same | Today's stream-json run stays |
| Other | Only one that speaks ACP: the ACP wire with your own command | The same | Plain text as today, or the ACP wire |

## 5. The two to settle

### 5.1 Gemini CLI

**What happened [V].** A maintainer wrote on 19 May 2026 that Google will "transition our terminal experience from Gemini
CLI to the brand-new Antigravity CLI" [S-GE1]. Since 18 June 2026 Gemini CLI no longer serves a free, Pro or Ultra Google
login; every page of its docs says "Gemini CLI was replaced by Antigravity CLI on June 18th, 2026". It is still released
each week (0.73.0 on 8 December), Apache-2.0, for Gemini Code Assist Standard and Enterprise, Google Cloud and paid API
keys [S-GE2].

**Is it worth supporting? [I]** Not as a CLI of its own to put work into, and not worth removing either:

- Once the ACP wire is there, Gemini CLI in the chat is a preset (`gemini --acp`) and a row of tests. Its card runs work
  today.
- Dropping the kind has a cost. Hersir refuses to remove a CLI that agents or a default line still run on
  (`clis.rs:160-168`), so a dropped kind needs a step at start that moves those agents to another CLI or keeps the kind
  readable, plus its tests. People who use it with an API key would lose a working setup for nothing.

**Recommendation.** Keep the kind, call it "Gemini CLI" on screen, leave it off the site, and add one line in Settings →
Coding CLIs when it is found: "Google replaced Gemini CLI with Antigravity. It still works with an API key." No card of its
own: the Antigravity card gives it the ACP preset if that fits the run, else it stays cards only.

**If Jefsev drops it instead:** one more card. At start, each Gemini CLI entry becomes an Other entry with the arguments
`-p {prompt} --output-format text -m {model}` (cards go on, as plain text), agents and lines on it follow, and the kind's
code and tests go. People on it lose the run panel's tool calls, resuming a stopped run, and the `.gemini` and `.env`
guards (GA-263, GA-322) unless those are kept for an Other whose program is `gemini`.

### 5.2 Other

- **Stays** as it is: a command you set yourself, the prompt as an argument or on stdin, output read as plain text, cards
  only (`cli.rs:207`). The pill keeps it greyed out, with a reason that is true: "reads plain text only: the chat needs a
  CLI that streams its answer and takes Hersir's tools".
- **New:** an Other entry can say that it speaks ACP, with the arguments that start that mode (`acp`, `--acp`, `agent
  stdio`). Then it runs on the ACP wire: the chat, the board checks and cards, as far as that CLI's ACP goes. This is the
  wire's plainest user, so it is built with the wire (card 2), and it makes Cursor, GitHub Copilot CLI, Kiro and the
  others on ACP's list usable without a card each.
- OpenCode stops being an Other preset (`src-tauri/src/clis.rs:230`) once it is a kind. An OpenCode entry someone added
  as Other keeps running as it does.

## 6. Options

### A. A print-mode parser per CLI (today's way, six times)

Each CLI's one-shot mode: `codex exec --json`, `opencode run --format json`, `grok -p --output-format streaming-json`,
`muse exec --json`, `agy -p --output-format stream-json`, `gemini -p --output-format stream-json`.

- **Takes:** a parser and an argument builder per CLI, like `Codex` and `Gemini` in `cli.rs`. No library.
- **Risks:** none of the six can answer a permission question in this mode [V, section 4]: they deny, cancel or
  auto-approve. So the chat on them breaks A2, or runs with everything approved. Per-run MCP is missing in three of them
  (Grok Build, Antigravity, Muse Code's `exec`) without writing your settings. Six formats to follow, two of them
  undocumented (Muse Code's, Grok Build 2.x's).
- **Size:** medium per CLI, and the result is second-rate. **Not recommended.**

### B. ACP for everything, Claude Code and Codex through their adapters too

- **Takes:** one ACP client. Claude Code through `claude-agent-acp`, Codex through `codex-acp` [S-A2].
- **Risks:** the two adapters are separate programs you would have to install beside the CLI, and Hersir installs
  nothing. Claude Code would lose what Hersir built on its own stream (messages during an answer, `rate_limit_event`, the
  model list, Always allow with the CLI's own suggestions). **Not recommended.**

### C. One adapter, three wires (recommended)

- Claude Code keeps its stream-json wire. ACP gets one wire for OpenCode, Grok Build, Muse Code, Antigravity, Gemini CLI
  and an Other that speaks it. Codex gets a wire for `codex app-server`, which is inside the `codex` program you already
  have, and is the only place it gives text as written, questions, limits and models [V here].
- **Libraries:** none needed. ACP and the app server are JSON-RPC, one JSON object per line, and Hersir already reads and
  writes such lines itself (`crates/gizai-mcp`, `process.rs`). The official Rust crate is there if wanted:
  `agent-client-protocol` 5.9.0, Apache-2.0, last release 11 December 2026, 7.6 million downloads, 197 crates build on
  it [S-A3]. It brings `futures`, `futures-concurrency`, `anyhow`, `tracing` and its own schema crate, and wants to own
  the read and write loop, which Hersir's `spawn_exec` already is (limits, logs, the memory slice, ending the process
  tree). **[I]** Write the small client by hand, with the schema's own names; about 15 message shapes are used.
- **Risks:** `codex app-server` is marked experimental (the `codex-acp` adapter of option B is built on it as well, so
  that risk is the same either way), and Muse Code's ACP too; Grok Build, Muse Code and Antigravity release every few
  days. A CLI's ACP may leave out a part (a system prompt, `usage_update`, `auth/status`): the adapter
  asks what it can do and Hersir shows the rest as "can't" (7.5). The fake CLIs can drift from the real ones: recordings
  of the real CLIs are kept as fixtures (7.7).
- **Size:** the adapter and the ACP wire are two large cards; then a small to medium card per CLI.

**Why C.** It is the only option where the chat on another CLI keeps A2 (questions come to the chat) and A5 (Hersir's
tools need no question), and it costs the least per CLI: five of the six ride one wire.

## 7. The design of option C

### 7.1 The adapter

Today's pipeline reads lines and turns them into events (`LineParser`, `process.rs:426`). ACP and the app server are
conversations: Hersir must write a line after it read one (`initialize`, then `session/new`, then `session/prompt`). So
the parser becomes a **wire** that may also write.

New file `crates/gizai-agents/src/wire.rs` (names word for word, the cards count on them):

```rust
/// One turn for any CLI: a chat answer, a board check or a card's run.
pub struct Turn {
    pub prompt: String,
    /// The CLI's own session to continue; None: a new one.
    pub session: Option<String>,
    /// Hersir's instructions for the session (the Chief's or a Coordinator's prompt). A CLI that takes none gets them
    /// in front of the prompt of a new session.
    pub instructions: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    /// The folder it works in, and more folders it may read.
    pub cwd: PathBuf,
    pub dirs: Vec<String>,
    /// The MCP servers of this turn only: Hersir's own, by name with its command, arguments and environment.
    pub mcp: Vec<McpServer>,
    pub asks: Asks,
    /// Don't keep the session (a board check).
    pub ephemeral: bool,
}

/// What happens with a permission question.
pub enum Asks {
    /// It goes to the chat and the turn waits (A2).
    Chat,
    /// Nobody watches: every question is denied at once (A2).
    Deny,
}

pub struct McpServer { pub name: String, pub command: String, pub args: Vec<String>, pub env: Vec<(String, String)> }

/// What one line of the CLI's output leads to.
#[derive(Default)]
pub struct Out {
    pub events: Vec<ChatEvent>,
    /// Lines to write on the CLI's stdin, in order.
    pub write: Vec<String>,
    /// The turn is over: close stdin.
    pub close: bool,
}

pub trait Wire: Send + 'static {
    /// The lines to write once the CLI has started.
    fn open(&mut self) -> Vec<String>;
    /// One line of the CLI's stdout.
    fn line(&mut self, line: &str) -> Out;
    /// The line that answers the question `request_id`; None when no such question waits.
    fn answer(&mut self, request_id: &str, answer: Answer) -> Option<String>;
    /// A message written during the answer (HT-63); None when this CLI takes none, and the message waits in the queue.
    fn say(&mut self, uuid: &str, text: &str) -> Option<String>;
    /// What to write to stop the turn, before the process gets a signal.
    fn stop(&mut self) -> Vec<String>;
    /// The output ended: the events still due.
    fn finish(&mut self) -> Vec<ChatEvent>;
}

/// What a kind of CLI can do, as Hersir drives it. The screens read it (7.5).
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Abilities {
    /// It can run the chat: it streams an answer, takes Hersir's MCP server for one run and resumes a session.
    pub chat: bool,
    /// Its permission questions can be answered.
    pub asks: bool,
    /// Always allow is offered.
    pub always_allow: bool,
    /// Text arrives as it is written (else a message at a time).
    pub text_as_written: bool,
    /// It takes a message during an answer.
    pub says: bool,
    /// It reports how full the session's context is (A11's 60%).
    pub context: bool,
    /// It reports your plan's limits.
    pub limits: bool,
    /// It reports a cost in money.
    pub cost: bool,
    /// It lists its models.
    pub models: bool,
}
```

- **One event shape.** Every wire gives `ChatEvent`s (`chat_stream.rs:10`), the richer of the two. A card's run on a new
  wire turns them into `RunEvent`s with one function, `stream::run_events(&ChatEvent) -> Vec<RunEvent>`. Claude Code's
  card runs keep their own parser.
- **Hersir's tools by one name.** Each wire gives a call of Hersir's own tool as `mcp__hersir__<tool>`, whatever the CLI
  calls it (Codex: an item with `server` and `tool`; Antigravity `mcp_hersir_<tool>`; Grok Build inside `use_tool`). Then
  the four places in `chat.rs` that tell Hersir's tools from outside ones (HT-18) stay as they are.
- **A5 without a flag.** A wire answers a question about Hersir's own tool itself (allow once) and gives no
  `PermissionAsk` for it. Claude Code keeps `--allowedTools=mcp__hersir`.
- **A kind's own part** is a small module, `crates/gizai-agents/src/kinds/<kind>.rs`: its arguments, the keys of the
  environment it may keep, its login check, where its models come from, how it names Hersir's tool, and its abilities.
  `kinds/mod.rs` has one table row per kind.
- **`spawn_exec`** takes a `Wire` in place of a `LineParser`: it writes `open()`'s lines, and after each line what `Out`
  says. `Answers::answer` and `Answers::say` ask the wire for the line, in place of Claude Code's fixed formats
  (`process.rs:128`, `:166`). Stop writes `stop()`'s lines first, then signals as today (`process.rs:411`).
- **One process per turn** stays, as with Claude Code: start, `initialize`, `session/load` or `session/new`, one prompt,
  end. A process that lives as long as the chat is left out.

### 7.2 The ACP wire

| Hersir | ACP |
| --- | --- |
| Start | `initialize` (protocol version 1, no file or terminal abilities of the client: the CLI uses its own). If the answer's `authMethods` need it: `authenticate` with the method the kind names |
| A new session | `session/new` with `cwd`, `mcpServers` (Hersir's), `additionalDirectories`, `systemPrompt` in append mode when `sessionCapabilities.systemPrompt` is there; else the instructions go in front of the prompt |
| Resume | `session/resume` when the agent has it, else `session/load` (which replays the conversation: those updates are dropped) |
| Model and effort | `session/set_config_option` for the option of category `model` and of `thought_level`, from the `configOptions` the session answered |
| The prompt | `session/prompt`; its answer's stop reason ends the turn: `ChatEvent::Result` |
| `ChatEvent::Init` | The session's id, once `session/new` or `session/load` answered. The MCP status is "connected" unless the answer or a `notice` says the server failed |
| `Delta`, `BlockStart` | `agent_message_chunk`; a new `messageId` starts a block |
| `ThinkingStart` | The first `agent_thought_chunk` of a row |
| `ToolStart`, `ToolUse` | `tool_call` (pending, then in progress) with its `name` or title and `rawInput` |
| `ToolResult` | `tool_call_update` with status completed or failed |
| `Context` | `usage_update`: `used`, and `size` as the window |
| `Compacting`, `Compacted` | `compaction_update` |
| `PermissionAsk` | `session/request_permission`: the request's id, the tool call, and the options as `suggestions` |
| Allow | The option of kind `allow_once` |
| Always allow | The option of kind `allow_always`; without one, the button isn't shown (`Abilities::always_allow`) |
| Deny | The option of kind `reject_once`; without one, the outcome `cancelled` |
| Stop | `session/cancel` |
| A board check | `session/close` and `session/delete` after it, where the agent has them |

What ACP can't give: a message during an answer (`says` is false: it waits in the queue), plan limits (`limits` false),
and for some agents a cost. OpenCode says in its `initialize` that it can be steered during an answer
(`_meta.steering.supported`), outside the protocol's own part: left for later.

### 7.3 The Codex wire

| Hersir | `codex app-server` |
| --- | --- |
| Start | `initialize` with Hersir as the client, `initialized` |
| A new session | `thread/start` with `cwd`, `model`, `approvalPolicy: "on-request"`, `sandbox: "workspace-write"` (the Chief's own folder holds only its notes), `developerInstructions`, `config: {"mcp_servers": {"hersir": {"command": …, "args": [], "env": {…}}}}` (tried here: Codex starts that server for the thread), `ephemeral` for a check |
| Resume | `thread/resume` with the thread's id |
| The prompt | `turn/start` with `threadId`, `input: [{"type":"text","text":…}]`, `effort` |
| Text as written | `item/agentMessage/delta` |
| Tool calls and results | `item/started` and `item/completed` for `commandExecution`, `fileChange`, `mcpToolCall`, `webSearch` |
| Context | `thread/tokenUsage/updated`: the last call's tokens and `modelContextWindow` |
| Limits | `account/rateLimits/updated`, and `account/rateLimits/read` once per turn: straight into `gizai_core::limits`, no more reading of the session log |
| The end | `turn/completed` |
| A question | `item/commandExecution/requestApproval`, `item/fileChange/requestApproval`, `item/permissions/requestApproval` |
| Allow, Always allow, Deny | `accept`, `acceptForSession`, `decline` |
| A message during an answer | `turn/steer` (`says` is true) |
| Stop | `turn/interrupt` |
| Models | `model/list`, with each model's own effort levels |
| Login | `account/read` |

The exact item shapes come from `codex app-server generate-json-schema --out <dir>`, which the Codex card runs in a
scratch `CODEX_HOME` and keeps the needed files as a fixture.

### 7.4 What changes in which files

| File | Change |
| --- | --- |
| `crates/gizai-agents/src/wire.rs` (new) | `Turn`, `Asks`, `McpServer`, `Out`, `Wire`, `Abilities` |
| `crates/gizai-agents/src/wires/claude.rs`, `acp.rs`, `codex.rs` (new) | The three wires |
| `crates/gizai-agents/src/kinds/` (new) | A module per kind and the table |
| `crates/gizai-agents/src/process.rs` | `spawn_exec` takes a `Wire`; `Answers` asks it for its lines |
| `crates/gizai-agents/src/cli.rs` | `Kind` gets `OpenCode`, `Grok`, `Muse`, `Antigravity`, `Acp`; card runs of those go through `kinds` |
| `crates/gizai-agents/src/run_env.rs` | The login keys each kind keeps: `XAI_API_KEY`, `META_API_KEY`, and OpenCode's providers' |
| `crates/gizai-core/src/clis.rs` | `KINDS`; `chat_problem` answers from the kind's abilities; `efforts` for the new kinds; `CODEX_EFFORTS` without a fixed list where the CLI lists its own |
| `src-tauri/src/chat.rs`, `coordinator.rs` | `own_setup` builds a `Turn`; `attempt_once`, the board check, the heartbeat and the look at a question start the plan's kind's wire. The refusals "needs a Claude Code CLI" (`chat.rs:788-790`, `coordinator.rs:104`, `chat.rs:3276`) go |
| `src-tauri/src/clis.rs` | `KNOWN` gets `opencode`, `grok`, `muse`, `agy`; `CliStatus` gets `can` and `login` |
| `src-tauri/src/limits.rs`, `crates/gizai-core/src/limits.rs` | Codex's limits from the wire |
| `src/types.ts`, `src/lib/clis.ts`, `src/components/CliSettings.tsx`, `src/components/chat/RunsOnPill.tsx`, `src/lib/runsOnPill.ts`, `src/components/DefaultsSettings.tsx`, `src/components/AgentForm.tsx` | The new kinds, their labels and letters, what each can't do |
| `docs/features/cli.md`, `docs/features/chief.md`, their `scripts/*-docs.test.mjs` | The Chief's and the Coordinators' line is any account that can run the chat |

**Data.** No migration: kinds are strings in the `clis` setting, and a thread's `session_id` already holds any CLI's
session id. A session belongs to the CLI that made it: when a chat's line moves to another kind, the next message starts
a fresh session with a handover, as it does today for another account (`chat.rs:1817`).

**Commands.** No Tauri command is added or removed. Two types grow (the contract of card 1 with card 8, word for word):

```ts
// src/types.ts
export type CliKind = "claude_code" | "codex" | "opencode" | "grok" | "muse" | "antigravity" | "gemini" | "acp" | "other";

/** What a kind of CLI can do as Hersir drives it (gizai_agents::wire::Abilities). */
export type CliCan = {
  chat: boolean; asks: boolean; alwaysAllow: boolean; textAsWritten: boolean; says: boolean;
  context: boolean; limits: boolean; cost: boolean; models: boolean;
};

// added to CliStatus (list_clis, save_clis, find_clis) and to ChatCli (chat_clis):
//   can: CliCan;
// added to CliStatus only:
//   /** "yes", "no" or "unknown" (the CLI has no way to tell, or wasn't asked yet). */
//   login: "yes" | "no" | "unknown";
//   /** What to type to sign in, like `codex login`; null for a kind without one. */
//   loginHint: string | null;
```

`claude_models(refresh, cli)` keeps its name and answers the models of any kind that lists them (`ModelOption` already
fits: `models.rs:14`); for a kind that lists none it answers an empty list, and the pill shows a text box for the model.

### 7.5 The screens, and what you see when a CLI can't do something

No new screen. Three places change, all built from components that are there.

```
Settings → Coding CLIs

  C  Claude Code   2.1.341                               ● signed in
     Claude Code            claude        the Chief, 12 agents
     + Add another Claude account

  X  Codex         0.175.0                               ● signed in
     Codex                  codex         Coordinators, 3 agents

  O  OpenCode      2.5.1                                 ○ not signed in
     OpenCode               opencode      nothing runs on it
     Not signed in. Type `opencode auth login` in a terminal, then Check again.     [Check again]

  G  Grok Build    2.0.21                                ● signed in
     Grok Build doesn't report your plan's limits to Hersir.

  Found on this computer:   A  Antigravity  agy                                     [Connect]

  Other
     my-agent   ~/bin/my-agent    ( ) reads plain text: cards only   (•) speaks ACP: chat and cards
                arguments: acp
```

```
Runs on, under the text box (the pill's popover)

  C Claude Code  │  Sonnet 5.5
  X Codex        │  GPT-6.2-Sol        effort: Low  Medium  High  …
  O OpenCode ░░░ │  (greyed) OpenCode: not signed in
  · my-script ░░ │  (greyed) my-script: reads plain text only
```

| The CLI can't… | What you see |
| --- | --- |
| …be found | As today: its row says the program isn't found (`CliStatus::problem`) |
| …run because you aren't signed in | Its row: "Not signed in. Type `<the kind's login command>` in a terminal, then Check again." In the pills it is greyed out with "not signed in". An answer that fails on it says the same. Hersir never signs in for you |
| …run the chat at all (Other, plain text) | Greyed out in the pills: "reads plain text only: the chat needs a CLI that streams its answer and takes Hersir's tools" |
| …speak ACP yet (an old version) | Its row: "`agy` 1.4 has no ACP mode: update it." Greyed out in the pills with the same words |
| …ask (never the case for a kind that runs the chat) | Not shown as a choice for the chat |
| …offer Always allow | The question has Allow and Deny only |
| …write text as it is written | The answer appears a message at a time; the working line still says what it does |
| …take a message during an answer | Your message waits in the queue, as it does today when an answer takes none |
| …say how full its context is | The status bar shows no context share for that chat, and a fresh session comes after 12 quiet hours only |
| …report limits | Usage → Subscription: "<name> doesn't report your plan's limits to Hersir" |
| …sandbox or ask by default (OpenCode) | Its row in Settings: "OpenCode allows everything unless your OpenCode permissions say ask or deny." |
| …report a cost | The cost shows as a dash, as for Codex today |
| …list its models | The model is a text box, as for Gemini and Other today |
| …take effort levels | No effort choice, as for Gemini today (`clis.rs:212`) |
| …start Hersir's tools | The answer fails as today when the `hersir` server doesn't connect (`ChatEvent::Init`'s `mcp_status`) |

Design rules kept: the signed-in mark is a dot with its words, not a colour alone; teal stays for an agent that works
now and gold for "needs you"; each text is one line of about 80 characters (`src/pages/SettingsTexts.test.ts`).

### 7.6 Security and privacy

- **Hersir never writes a CLI's settings.** Its MCP server goes in for one run: a file for Claude Code, `session/new` for
  ACP, `thread/start`'s `config` for Codex. No `mcp add`, no file in `~/.codex`, `~/.grok`, `~/.gemini` or
  `~/.config/…`. A CLI that has no such way doesn't run the chat.
- **Tests and fixtures** set `HOME`, `CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `GROK_HOME`, `GEMINI_CLI_HOME` and the `XDG_*`
  folders to a scratch folder first (`AGENTS.md`, Never).
- **The turn's token** is in the MCP server's environment, in a message on stdin, not in a file: better than today's
  config file, which has to be deleted after the init line (`process.rs:50`).
- **Keys.** A run keeps only its own CLI's login keys (`run_env.rs:21`): each kind's card adds its own.
- **Your CLI's own rules decide** (A3), as for Claude Code since HT-19. What that means per CLI is in section 8. Two
  things to know: Grok Build and Muse Code read parts of your Claude Code setup by themselves, and OpenCode's background
  service is shared with your own OpenCode windows.
- **OpenCode's service.** `opencode acp` starts a private server of its own and leaves your background service alone
  [V here, and its source S-O4]. Every other OpenCode command Hersir runs (`auth list`, `models`) gets `--standalone`,
  so it never joins, starts or stops the service your own OpenCode windows use.
- **OpenCode asks little and has no sandbox.** Its default allows everything but reading `.env` files [S-O6]. On
  OpenCode a card's run may do what you may, unless your own `permissions` say ask or deny. That is A3 as it stands (the
  CLI's own rules decide), and the screens say it (7.5).
- **Vendor terms.** Google's allow it by name [S-AG11]. For the others Hersir runs the unmodified CLI with your own
  login, as it does with Claude Code and Codex now.

### 7.7 How it is tested

- **Tests first, fake CLIs only.** Two new fakes in `crates/gizai-agents/tests/`, both in node so they run on Linux, macOS
  and Windows, as `fake-claude-ask.cjs` does:

| Fake | Stands in for | What it does |
| --- | --- | --- |
| `fake-acp.cjs` | OpenCode, Grok Build, Muse Code, Antigravity, Gemini CLI, an Other that speaks ACP | Speaks ACP version 1 on stdio. Starts the MCP servers `session/new` gives it (the real `hersir-mcp` shim) and calls a tool, as `fake-claude-chat.py` does. `FAKE_KIND` picks a CLI's habits: `grok` calls MCP tools through `use_tool`; `antigravity` advertises no system prompt and names tools `mcp_<server>_<tool>`; `muse` offers `allow_once`, `allow_session`, `abort`; `gemini` and `opencode` the plain shapes. The prompt steers it, with the words the Claude fake uses: `FAKE_ASK <tool>` (a `session/request_permission`), `FAKE_NOT_LOGGED_IN`, `FAKE_CHAT_HANG`, `FAKE_CHAT_FAIL`, `FAKE_CONTEXT <n>` (a `usage_update`), `FAKE_LOST_SESSION`, `FAKE_NO_ALWAYS`. It writes its arguments and each line it reads to stderr |
| `fake-codex-app-server.cjs` | `codex app-server` | The JSON-RPC conversation of 7.3, the same steering words, plus `FAKE_LIMITS` (an `account/rateLimits/updated`) and `FAKE_STEER` (takes a `turn/steer`). With `login status` as its arguments it prints "Not logged in" and exits 1 unless `FAKE_LOGGED_IN=1` |

- `fake-cli.sh` keeps Codex's `exec` and Gemini's stream for the card runs that stay on them.
- **Recordings.** `scripts/record-cli.mjs <kind> -- <command…>` (built in card 2) runs one real turn ("Say hi, then list
  this folder") against a real CLI and saves every line both ways, with tokens and home paths cut out, to
  `crates/gizai-agents/tests/fixtures/<kind>-<version>.jsonl`. A test replays each recording through the wire. Jefsev runs
  it once per CLI with his own login (it costs one small turn); an agent never does.
- Each wire: unit tests per message, and flow tests in `src-tauri/tests/it/` like `chat_flow_test.rs` (an answer, a
  question allowed and denied, a board check that denies, a resumed session, a fresh one with a handover, a stop).
- `scripts/ui-test.sh` gets one start that answers on a fake ACP CLI.

### 7.8 Left out

- A CLI process that lives as long as the chat (one per turn stays).
- Muse Code's own protocol (`muse serve`): its ACP is enough to start with. Its limits would need it.
- Signing in from Hersir, installing or updating a CLI.
- Hersir's own sandbox or tool rules for the new CLIs (the project's goal: no settings of Hersir's own for what a CLI
  settles).
- CLIs not named on the card. An Other that speaks ACP covers them without a card.
- Usage limits for the ACP kinds, until ACP's "quota pools" are stable.

## 8. What changes in the plan's assumptions

| | Today | After |
| --- | --- | --- |
| **A2** questions come to the chat | Claude Code only | Every kind that runs the chat: ACP's `session/request_permission` and Codex's approval requests become the same question. Always allow is there when the CLI offers it. A run nobody watches still gets Deny at once |
| **A3** your CLI's own setup | Claude Code: your settings and the project's (HT-19) | The same rule for each: the CLI starts as when you type it. Codex reads `config.toml`, and a project's only when you trusted it; OpenCode its own and the project's config, and **allows everything by default, without a sandbox**; Grok Build its own **and your Claude Code setup**, a project's only when you trusted the folder; Muse Code its own and your Claude and Codex skills; Antigravity its own under `~/.gemini`. Gemini CLI keeps its guards (`.gemini`, `.env`) |
| **A5** Hersir's tools need no question | `--allowedTools=mcp__hersir` | Claude Code: the same. The others: the wire answers a question about Hersir's own tool itself |
| **A6** Codex keeps its three settings, the chat stays on Claude Code | Both | **The chat runs on every kind that can** (`Abilities::chat`). A Codex chat turn asks (`on-request`) in place of `never`. A Codex card's run keeps the three settings until card 9 moves it to the app server; then its questions come to the chat as Claude Code's do, and the sandbox stays `workspace-write` |
| **A7** Claude Code's auto memory is off | `CLAUDE_CODE_DISABLE_AUTO_MEMORY` | Claude Code: the same. The others' own memories (Gemini's `save_memory`, Codex's, Muse Code's) are not Hersir's to switch: each CLI card turns its one off where the CLI has a switch for one run, and says so in the docs where it has none |
| **A10** which line a card's run uses | The card's pick, the agent's, the project's, the agents' default | Unchanged |
| **A11** a fresh session after 12 quiet hours or 60% | Both, from Claude Code's numbers | 12 hours for every kind. 60% where the CLI reports its context (`Abilities::context`): ACP's `usage_update`, Codex's `thread/tokenUsage/updated`. Else the CLI's own compaction does it. Moving a chat to another kind always starts a fresh session with a handover |
| **A4**, **A8**, **A9** | | Unchanged. No column is added or dropped |

Also changed, though not an assumption: "With only Codex installed, Hersir … runs every agent but the Chief on it"
(`docs/features/cli.md:11`, `src-tauri/src/clis.rs:267`). Once Codex runs the chat, the Chief can run on it too.

## 9. Proposed cards

Two cards for the shared adapter, then a card per CLI.

- **Order:** 1 → 2 → 4 → 5 → 6 → 7, with 3 beside 2, 8 beside 2 to 7, and 9 last.
- **At the same time:** 2 and 3 (their own files, both after 1); 8 with any of 2 to 7 (frontend only, on card 1's
  contract).
- **Cards 4 to 7** each add a file of their own (`kinds/<kind>.rs`), and a few lines in the same six files:
  `kinds/mod.rs`, `cli.rs` (`Kind`), `run_env.rs`, `prompt.rs`, `src-tauri/src/clis.rs` (`KNOWN`) and `fake-acp.cjs`. So
  they are chained in this plan, as the HT plan chains cards that share files. They can be built at once if speed
  matters more: the changes are additions, and each merges main in before its pull request.
- `src-tauri/src/chat.rs` is changed by card 1 only, which keeps it out of the per-CLI cards.

**Before cards 5, 6 and 7 start:** Jefsev installs that CLI, signs in, and runs `scripts/record-cli.mjs` once (card 2
builds it). Without a recording the card can still be built from the docs, and says in its result what wasn't checked
against the real CLI.

### Feature 1: the shared adapter

**Card 1. One adapter for every coding CLI** · backend · To do · builds on: nothing

- **Why:** the chat is built on Claude Code's own lines in `process.rs` and `chat.rs`. Nothing else can plug in.
- **Build:** `wire.rs` as in 7.1, word for word. Claude Code's stream as the first wire, with no change in what it does.
  `spawn_exec` takes a `Wire`. `own_setup` builds a `Turn`. `kinds/` with the rows for `claude_code`, `codex`, `gemini`
  and `other` as they are today. `chat_problem` answers from `Abilities::chat`. `CliStatus` and `ChatCli` get `can`,
  `CliStatus` gets `login` ("unknown" for now) and `loginHint`, as in 7.4.
- **Out of scope:** any new kind; any new wire; the screens.
- **Acceptance:**
  - [ ] Every test that passes on main passes, with the fake Claude Code unchanged.
  - [ ] `chat_problem` for Codex, Gemini and Other still gives a reason, now from their abilities, and the four pinned
        tests follow its words.
  - [ ] `list_clis` and `chat_clis` answer `can` for each CLI; `src/types.ts` and the contract tests have it.
  - [ ] A wire can write a line after it read one: a unit test with a two-step fake wire.
  - [ ] `cargo test --workspace`, `npm test`, `npm run build`.

**Card 2. The ACP wire, and an Other CLI that speaks ACP** · backend · To do · builds on: 1

- **Why:** five of the six CLIs, and some fifty others, speak ACP. One wire serves them all.
- **Build:** `wires/acp.rs` as in 7.2. `fake-acp.cjs` as in 7.7. The kind `acp`: an Other entry with its own command
  and arguments that runs the chat, the board checks and cards on the wire. `stream::run_events`. `scripts/record-cli.mjs`
  and the replay test. A recording of Gemini CLI's `initialize` (no login needed) as the first fixture.
- **Out of scope:** OpenCode, Grok Build, Muse Code and Antigravity as kinds; the form in Settings (card 8: until then
  the kind is saved through `save_clis` in tests).
- **Acceptance:**
  - [ ] With the fake: an answer streams as it is written, calls a tool of Hersir's, and ends; the next message resumes
        the session.
  - [ ] A question shows under Waiting for you; Allow, Always allow and Deny each send the right option. A board check
        denies at once.
  - [ ] A question about Hersir's own tool never shows.
  - [ ] An agent without a system prompt ability gets the instructions in front of a new session's first prompt, and
        not again when it resumes.
  - [ ] 60% of the context starts a fresh session with a handover, from `usage_update`.
  - [ ] A card's run on the kind ends with its `HERSIR_RESULT` line read, and a stopped run continues.
  - [ ] Not signed in (`FAKE_NOT_LOGGED_IN`): the answer fails with the kind's sign-in line.
  - [ ] The tests run on Linux, macOS and Windows.

### Feature 2: Codex

**Card 3. Codex answers in the chat** · backend · To do · builds on: 1 · can be built beside 2

- **Why:** Codex is the second CLI people have, and with only Codex installed Hersir has no Chief.
- **Build:** `wires/codex.rs` as in 7.3. `fake-codex-app-server.cjs`. Models and their effort levels from `model/list`
  (the fixed `CODEX_EFFORTS` goes; an agent's saved `minimal` runs as `low`, with a note in its run log). Login from
  `codex login status`. Limits from the wire. The first start with only Codex installed puts the Chief on it too.
- **Out of scope:** Codex's card runs (card 9).
- **Acceptance:**
  - [ ] The flow tests of card 2, on the Codex fake.
  - [ ] A message during an answer goes in with `turn/steer`.
  - [ ] Usage → Subscription shows Codex's limits after a chat turn.
  - [ ] The effort choices for a Codex line are the picked model's own.
  - [ ] A Codex older than the app server's version 2 protocol says in its row that it must be updated, and stays
        greyed out for the chat.

**Card 9. A Codex card's run on the app server** · backend · To do · builds on: 3 · last

- **Why:** `-c key=value` is deprecated in Codex 0.175.0 and every Codex run is built from it; and a Codex run can ask
  now, so A6's "approval never" isn't needed.
- **Build:** a card's run on Codex through `wires/codex.rs`: `sandbox: workspace-write` with the writable roots and
  network of today (`cli.rs:241-252`), `approvalPolicy: on-request`, questions to the chat as Claude Code's (HT-19). The
  `codex exec` builder and parser go, with the Codex part of `fake-cli.sh`.
- **Out of scope:** any other sandbox setting.
- **Acceptance:**
  - [ ] A Codex card's run starts without one `-c`.
  - [ ] What the sandbox refuses asks in the chat; the run waits; Deny lets it go on without.
  - [ ] A stopped run continues its thread.
  - [ ] The commit folders of the repository's git folder are still writable and its `config` and `hooks` are not
        (GA-263's tests).

### Feature 3: the CLIs on the ACP wire

Each of these four: the kind's module (its arguments, login check, keys, models, how it names Hersir's tool, its
abilities), its row in the two tables, its habits in `fake-acp.cjs`, its recording replayed, and "How this run works"
for it (`prompt.rs:430`). Each: out of scope is anything in `chat.rs` and the screens.

**Card 4. OpenCode** · backend · To do · builds on: 2

- **Why:** it is on the site, it is installed here, and today it is only an Other preset.
- **Build:** the kind `opencode` (`opencode acp`). Hersir's instructions through `OPENCODE_CONFIG_CONTENT`
  (`instructions`), else in front of the first prompt. Hersir's tools read as `hersir_<tool>`. Login from `opencode auth
  list --format json --standalone`. Models and effort from the session's options. The line in Settings that OpenCode
  allows everything by default. The Other preset goes from `KNOWN`. A recording of its `initialize` (no login needed) as
  a fixture; a full one when Jefsev signs it in.
- **Acceptance:**
  - [ ] The flow tests of card 2 with `FAKE_KIND=opencode`.
  - [ ] Every OpenCode command Hersir starts other than `acp` has `--standalone`: no Hersir run joins, starts or stops the
        service your own OpenCode uses.
  - [ ] An OpenCode entry saved as Other before keeps running as it did.

**Card 5. Grok Build** · backend · To do · builds on: 2 · needs Jefsev's recording

- **Why:** on the site.
- **Build:** the kind `grok` (`grok agent stdio`), `authenticate` with its cached login, `XAI_API_KEY` kept, Hersir's
  tool read from `use_tool`. The docs' line that it loads your Claude Code setup.
- **Acceptance:**
  - [ ] The flow tests with `FAKE_KIND=grok`; a tool of Hersir's called through `use_tool` counts as Hersir's own, and
        one from outside as from outside (HT-18).
  - [ ] Version 1.x and 2.x both start, or the older one's row says it must be updated.

**Card 6. Muse Code** · backend · To do · builds on: 2 · needs Jefsev's recording

- **Why:** on the site.
- **Build:** the kind `muse` (`muse acp`), account login only, its three choices (`allow_once`, `allow_session`,
  `abort`) as Allow, Always allow and Deny.
- **Acceptance:**
  - [ ] The flow tests with `FAKE_KIND=muse`.
  - [ ] With only `META_API_KEY` and no account login, its row says the chat needs you to sign in with `muse login`.

**Card 7. Antigravity** · backend · To do · builds on: 2 · needs Jefsev's recording

- **Why:** on the site, and Google's replacement for Gemini CLI.
- **Build:** the kind `antigravity` (`agy acp`), login from `agy login --status`, the instructions in front of the
  first prompt, tools named `mcp_hersir_<tool>`. If Gemini CLI stays (5.1): its ACP preset for the chat, and the line
  that says it was replaced.
- **Acceptance:**
  - [ ] The flow tests with `FAKE_KIND=antigravity`.
  - [ ] On Linux without a keyring, its row says what `agy` said, not a blank failure.
  - [ ] No file under `~/.gemini` is written by a Hersir run (the test's scratch home stays as it was, but for what
        `agy` itself keeps there).

### Feature 4: the screens

**Card 8. Coding CLIs and the pills show every CLI and what it can do** · frontend · Design (a quick look: no new
screen) · builds on: 1 · can be built beside 2 to 7

- **Why:** HT-59's pills grey the other CLIs out with one fixed reason; Settings knows four kinds.
- **Build:** 7.5. The kinds' names and letters; the signed-in dot with Check again; the "can't" lines from `can`; Other's
  two forms; the effort choices from the model; `docs/features/cli.md` and `chief.md` with their pinned tests;
  the localStorage keys in `src/rebrand.test.ts` if any is added.
- **Out of scope:** new commands; a sign-in from Hersir.
- **Acceptance:**
  - [ ] A CLI with `can.chat` is a choice in the Chief's and the Coordinators' pills; one without is greyed out with its
        own reason.
  - [ ] Settings → Defaults takes any account that can run the chat for the Chief and the Coordinators.
  - [ ] Each "can't" of the table in 7.5 has its text, one line of about 80 characters.
  - [ ] No text says "Inbox", "New task" or "New chat"; a status shown by colour has a dot.
  - [ ] `npm test`, `npm run build`, `scripts/ui-test.sh` with its new start on a fake ACP CLI.

### What I couldn't check

- **Grok Build, Muse Code and Antigravity are not installed here:** everything about them is from their docs, read
  through a web tool. Their ACP modes were not tried. Grok Build's event shapes are from the 1.x repository only.
- **Codex and OpenCode:** checked on the installed programs up to the point where a login or a prompt is needed. Not
  seen: a real turn, a real approval request, how Codex names an MCP tool to the model, what the modes of
  `default_tools_approval_mode` mean, and whether `OPENCODE_CONFIG_CONTENT` reaches `opencode acp`'s own server.
- **Whether Muse Code works in the Netherlands**, and what Grok Build's and Antigravity's plans cost.
- **No prompt was sent to any CLI,** so no real answer, tool call or permission question was seen: the recordings are
  for that.
- **Figma** wasn't needed: this card has no frame.

## 10. Open questions for Jefsev

1. **Gemini CLI: keep or drop?** Recommended: keep, off the site, with the "replaced by Antigravity" line (5.1).
2. **Codex through its own app server (recommended) or through the `codex-acp` adapter?** The app server is inside
   `codex` and gives limits and models, but OpenAI marks it experimental. The adapter would save card 3's wire, cost you
   an extra program to install, and is itself built on the same app server.
3. **Will you install Grok Build, Muse Code and Antigravity, sign in, and run the recording script once each?** It
   costs one small turn per CLI. Recommended: yes, before their cards start; else those cards are built from docs alone.
4. **Muse Code over ACP takes an account login only, no API key.** Good enough to start? Recommended: yes; Meta's own
   protocol is a later card if the key or the limits matter.
5. **Other CLIs that speak ACP: in card 2 (recommended) or left out?** It is the wire's test bed and opens some fifty
   more CLIs.
6. **Codex's card runs (card 9): now or after the launch?** Recommended: after cards 3 to 8, but not dropped: `-c` is
   on its way out.
7. **Each CLI's own rules decide what a run may do (A3), as for Claude Code.** Grok Build then also loads your Claude
   Code MCP servers and hooks, by its own default. Leave that to the CLI (recommended), or switch its Claude compat off
   in Hersir's runs?
8. **The site:** all six can be promised for the Chief, the Coordinators and the agents once the cards are in. Until
   Grok Build, Muse Code and Antigravity are recorded, "beta" would be the honest word for those three.

## 11. Sources

All read on 15 December 2026.

**On this computer [V here]:** Claude Code 2.1.341, Codex CLI 0.175.0 (`/usr/lib/openai-codex/bin/codex`), OpenCode
2.5.1 (`/usr/lib/opencode/opencode`), Gemini CLI 0.65.0 (mise): their `--help`, and the commands in section 3.

**Codex CLI** (source at tag `rust-v0.175.0`; docs for 0.177.x; developers.openai.com/codex now redirects to
learn.chatgpt.com/docs)

- [S-C1] https://learn.chatgpt.com/docs/non-interactive-mode
- [S-C2] https://learn.chatgpt.com/docs/developer-commands?surface=cli
- [S-C3] https://learn.chatgpt.com/docs/auth
- [S-C4] https://learn.chatgpt.com/docs/extend/mcp?surface=cli, https://learn.chatgpt.com/docs/config-file/config-reference
- [S-C5] https://learn.chatgpt.com/docs/app-server, and the files under
  https://raw.githubusercontent.com/openai/codex/rust-v0.175.0/codex-rs/app-server-protocol/schema/typescript/v2/
- [S-C6] https://learn.chatgpt.com/docs/agent-approvals-security
- [S-C7] https://learn.chatgpt.com/docs/config-file/config-advanced, https://learn.chatgpt.com/docs/hooks
- [S-C8] https://raw.githubusercontent.com/openai/codex/rust-v0.175.0/codex-rs/exec/src/exec_events.rs
- [S-C9] https://raw.githubusercontent.com/openai/codex/rust-v0.175.0/codex-rs/exec/src/lib.rs
- [S-C10] https://github.com/openai/codex/issues/62416 (a user's report, 0.169.x)
- [S-C11] https://github.com/openai/codex/pull/65357, and `codex-rs/utils/cli/src/legacy_fields.rs` at `rust-v0.175.0`
- [S-C12] https://learn.chatgpt.com/docs/codex-sdk
- [S-C13] https://github.com/agentclientprotocol/codex-acp (Apache-2.0)
- Also: https://github.com/openai/codex/releases (Apache-2.0)

**OpenCode** (source at tag `v2.5.1` under https://raw.githubusercontent.com/anomalyco/opencode/v2.5.1/; the repository
moved from sst/opencode to anomalyco/opencode; MIT)

- [S-O1] https://opencode.ai/docs/cli/, https://opencode.ai/docs/config, `packages/cli/src/server-process.ts`
- [S-O2] https://opencode.ai/docs/cli/providers/, https://opencode.ai/docs/providers,
  `packages/cli/src/commands/handlers/auth/list.ts`
- [S-O3] `packages/cli/src/commands/commands.ts`, `packages/cli/src/run/noninteractive.ts`,
  `packages/cli/src/session-target.ts`
- [S-O4] https://opencode.ai/docs/cli/acp/, `packages/cli/src/acp/` (`agent.ts`, `service.ts`, `sessions.ts`,
  `translate.ts`, `permission.ts`, `turn.ts`)
- [S-O5] https://opencode.ai/docs/mcp-servers, `packages/core/src/config.ts`
- [S-O6] https://opencode.ai/docs/permissions
- [S-O7] https://opencode.ai/docs/instructions/
- [S-O8] `packages/schema/src/token-usage.ts`, `packages/schema/src/usage-limits.ts`
- [S-O9] https://opencode.ai/docs/migrate-v1/
- Also: https://api.github.com/repos/anomalyco/opencode/releases/tags/v2.5.1 (published 9 December 2026)

**ACP**

- [S-A1] https://raw.githubusercontent.com/agentclientprotocol/agent-client-protocol/main/schema/v1/schema.json,
  `meta.json` and `CHANGELOG.md` beside it (schema 1.38.0, 11 December 2026; Apache-2.0)
- [S-A2] https://agentclientprotocol.com/get-started/agents.md
- [S-A3] https://crates.io/crates/agent-client-protocol (5.9.0), https://github.com/agentclientprotocol/rust-sdk

**Grok Build** (docs for 2.0.21; repository at 1.0.45, synced 29 September 2026)

- [S-G1] https://docs.grok.com/build/cli/headless-scripting.md, https://docs.grok.com/build/whats-new.md
- [S-G2] https://docs.grok.com/build/cli/reference.md, https://docs.grok.com/build/features/sessions.md,
  https://docs.grok.com/developers/models.md
- [S-G3] https://github.com/xai-org/grok-build (Apache-2.0): its user guide chapters 02, 07, 14, 15, 16 under
  `crates/codegen/xai-grok-pager/docs/user-guide`, and `crates/codegen/xai-grok-pager/src/headless.rs`
- [S-G4] https://docs.grok.com/build/features/mcp-servers.md
- [S-G5] https://docs.grok.com/build/features/permissions.md, https://docs.grok.com/build/enterprise.md
- [S-G6] https://docs.grok.com/build/features/sandbox.md
- [S-G7] https://docs.grok.com/build/settings.md, https://docs.grok.com/build/features/project-rules.md,
  https://docs.grok.com/build/features/hooks.md
- Also: https://grok.com/news/grok-build-cli, https://registry.npmjs.org/@xai-official/grok

**Muse Code** (1.4.28)

- [S-M1] https://dev.meta.ai/docs/muse-code and its page `/auth`
- [S-M2] https://dev.meta.ai/docs/muse-code/configuration, `/extending`, `/agents`, `/changelog`
- [S-M3] https://meta-models.github.io/muse-code-sdk/1.4/ (`guides/msp-wire/`, `guides/msp-concepts/approvals/`,
  `generated/msp/methods/session-start/`, `openapi/msp.openapi.yaml`), https://github.com/meta-models/muse-code-sdk (MIT)
- [S-M4] https://meta-models.github.io/muse-code-sdk/1.4/guides/editors-acp/
- [S-M5] https://meta-models.github.io/muse-code-sdk/1.4/guides/extend/mcp-servers/
- [S-M6] https://dev.meta.ai/docs/muse-code/permissions
- [S-M7] https://dev.meta.ai/docs/models.md
- [S-M8] https://dev.meta.ai/help/accounts-and-login/supported-countries,
  https://dev.meta.ai/legal/geographic-use-policy

**Antigravity** (CLI 1.5.30)

- [S-AG1] https://antigravity.google/docs/cli/headless/
- [S-AG2] https://antigravity.google/docs/install?tab=cli, https://antigravity.google/docs/cli/reference/
- [S-AG3] https://antigravity.google/docs/cli/troubleshooting/
- [S-AG4] https://antigravity.google/docs/ide/extensions/acp, https://antigravity.google/docs/cli/acp/
- [S-AG5] https://antigravity.google/docs/cli/conversations/
- [S-AG6] https://antigravity.google/docs/mcp/
- [S-AG7] https://antigravity.google/docs/changelog/
- [S-AG8] https://antigravity.google/docs/permissions/, https://antigravity.google/docs/sandbox/
- [S-AG9] https://antigravity.google/docs/settings?tab=cli, https://antigravity.google/docs/rules/
- [S-AG10] https://antigravity.google/docs/models/
- [S-AG11] https://antigravity.google/terms

**Gemini CLI** (main branch, 0.73.0 stable)

- [S-GE1] https://github.com/google-gemini/gemini-cli/discussions/27274
- [S-GE2] https://github.com/google-gemini/gemini-cli/releases, its `README.md`,
  https://geminicli.com/docs/get-started/authentication/
- [S-GE3] `packages/cli/src/acp/acpRpcDispatcher.ts`, `acpSessionManager.ts`, `acpSession.ts` and `docs/cli/acp-mode.md`
  under https://raw.githubusercontent.com/google-gemini/gemini-cli/main/
- [S-GE4] `docs/reference/policy-engine.md` there
- [S-GE5] `docs/reference/configuration.md` there
