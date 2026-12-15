# Every coding CLI: the plan

HT-77, research. Written 15 December 2026 on main at `f423c227`. No code changed.

**Status of this file: first part.** The project as it is now and what was checked on this computer are in. The tables per
CLI, the options, the design and the cards follow in the next commit of this run.

Marks: **[V]** verified, with where (a file and line of this repository, a command run here, or a primary source);
**[I]** my judgement.

## 2. The project now

### What the chat, the board checks and the card runs use today

| Run | Where it is built | CLI | What it gets from the CLI |
| --- | --- | --- | --- |
| A chat answer of the Chief or a Coordinator | `src-tauri/src/chat.rs:2393` (`attempt_once`), arguments from `own_setup` at `chat.rs:2373` | Claude Code only (`chat_problem`, `crates/gizai-core/src/clis.rs:207`) | Text as it is written, tool calls with id and input, tool results, the session id, Hersir's MCP server's status, context tokens, usage limits, permission questions, messages taken in during an answer (`crates/gizai-agents/src/chat_stream.rs:10`) |
| A board check | `chat.rs:3121` | Claude Code only | The same stream, never resumed (`no_session_persistence`), a question is denied at once |
| The Chief's heartbeat and its look at an agent's question | `chat.rs:3336`, `chat.rs:3620` | Claude Code only (`chat.rs:3275`) | The same |
| A card's run | `crates/gizai-agents/src/cli.rs:175` (`task_exec`), started from `src-tauri/src/runs.rs` | Claude Code, Codex, Gemini, Other (`cli.rs:14`) | `RunEvent`s (`crates/gizai-agents/src/stream.rs:7`): init, text, tool use, tool result, result, refused, limits, permission question |

**[V]** Every run of the Chief and the Coordinators gets one MCP server from Hersir: `hersir`, a stdio program (the
`hersir-mcp` shim) with two environment values, the socket and the turn's token (`chat.rs:2347-2357`). Claude Code names its
tools `mcp__hersir__<tool>` (`crates/gizai-agents/src/mcp_run.rs:18`). Hersir's chat counts on that name in four places
(`chat.rs:320`, `1876`, `2549`, `2980`): a tool with another name is "from outside Hersir" (HT-18).

**[V]** A card's run gets no MCP server from Hersir at all (`runs.rs:1535`, `mcp_servers: vec![]` at `runs.rs:1612`). Its
only way back is the `HERSIR_RESULT` line at the end of its last message. So a card's run needs much less from a CLI than
the chat does.

### What is Claude Code's own in today's code

- **[V]** The command line: `ClaudeArgs` (`crates/gizai-agents/src/claude.rs:13`), with `--output-format stream-json`,
  `--input-format stream-json`, `--include-partial-messages`, `--permission-prompt-tool stdio`, `--mcp-config`,
  `--append-system-prompt`, `--session-id` / `--resume`, `--add-dir`, `--allowedTools`, `--effort`, `--model`.
- **[V]** Answering a permission question: a `control_response` line on stdin (`crates/gizai-agents/src/process.rs:76`).
  A message written during an answer: a user line on stdin, echoed back (`process.rs:160`).
- **[V]** The model list: Claude Code's `initialize` control request (`crates/gizai-agents/src/models.rs:55`).
- **[V]** Usage limits: Claude Code's `rate_limit_event` line and the text of a failed answer
  (`crates/gizai-core/src/limits.rs:5-14`, `chat_stream.rs:320`). Codex's are read from its session log after a card's run
  (`limits.rs:10`).
- **[V]** A11 (a fresh session after 12 quiet hours or 60% of the context): `RENEW_AFTER_MS` and `RENEW_AT_PERCENT`
  (`crates/gizai-core/src/chat.rs:1693-1696`). The 60% needs the session's context tokens and the model's window, which
  Claude Code's stream gives (`chat_stream.rs:22-26`); without them Hersir takes 200,000 or a million (`chat.rs:2678`).

### What the other kinds get today (card runs only)

- **[V]** Codex: `codex exec --json … -`, the prompt on stdin, resumed with `codex exec resume … <session>`; approval
  `never`, sandbox `workspace-write` with network, web search by the agent's switch, all set with `-c key=value`
  (`cli.rs:226-264`). Its text arrives per finished message, not as it is written (`cli.rs:729`).
- **[V]** Gemini: `gemini --output-format stream-json --skip-trust --extensions none --allowed-mcp-server-names <none>
  --approval-mode auto_edit`, the prompt on stdin (`cli.rs:432-451`); its own system settings file per run
  (`cli.rs:334`); no run in a worktree with a `.gemini` folder (`cli.rs:268`).
- **[V]** Other: your own arguments with `{prompt}` and `{model}`, output read as plain text, no session to resume
  (`cli.rs:46`, `cli.rs:483`, `cli.rs:892`).
- **[V]** OpenCode, Cursor Agent and Crush are offered as "Other" with ready arguments when found on this computer
  (`src-tauri/src/clis.rs:227-233`).
- **[V]** Effort levels: Claude Code and Codex only (`clis.rs:212`). Codex's list in the code is minimal, low, medium,
  high, xhigh (`clis.rs:16`, `src/lib/clis.ts:24`).

### Where a kind is named

**[V]** A CLI's kind is a string in the `clis` setting (JSON), not a database column with a check: a new kind needs no
migration (`crates/gizai-core/src/clis.rs:14-17`, `:93`). It is named in: `gizai-core/src/clis.rs` (`KINDS`, `efforts`,
`chat_problem`), `gizai-agents/src/cli.rs` (`Kind`, `Parser`), `gizai-agents/src/run_env.rs:21-27` (the keys a run may
keep), `gizai-agents/src/tool_catalog.rs`, `gizai-agents/src/prompt.rs:386-447` ("How this run works"), `src/types.ts:184`,
`src/lib/clis.ts:10-26`, `src/components/CliSettings.tsx`, `src-tauri/src/clis.rs:227` (`KNOWN`), and the docs
`docs/features/cli.md`.

### The tests' fake CLIs

**[V]** `crates/gizai-agents/tests/fake-cli.sh` stands in for Codex, Gemini and Other (picked by `FAKE_KIND`), and
`fake-claude-chat.py` for Claude Code in the chat (it starts the real `hersir-mcp` shim from the MCP config and calls its
tools). `fake-claude-ask.cjs` asks permission questions.

## What was checked on this computer

All of it with `HOME`, `CODEX_HOME`, `CLAUDE_CONFIG_DIR` and the `XDG_*` folders set to a scratch folder in the run's
temp folder, without a login, and without sending a prompt.

| CLI | Version here | What was run | What it showed |
| --- | --- | --- | --- |
| Claude Code | 2.1.341 | `claude --version` | The version only; the rest is from Hersir's own code |
| Codex CLI | 0.175.0 | `--help` of `codex`, `exec`, `exec resume`, `app-server`, `login`, `mcp add`; `codex login status`; `codex app-server generate-json-schema`; an `initialize`, `account/read`, `model/list` and `account/rateLimits/read` on `codex app-server` | See below |
| OpenCode | 2.5.1 | `--help` of `opencode`, `run`, `acp`, `serve`, `auth list`, `mcp add`; `opencode auth list --format json --standalone` | See below |
| Gemini CLI | 0.65.0 (mise's copy; no default version set) | `--help`; an ACP `initialize` on `gemini --acp` | See below |
| Grok Build, Muse Code, Antigravity | not installed | nothing | From their docs only |

**Codex 0.175.0 [V]**

- `-c key=value` is now marked "Deprecated. Override a legacy configuration key." in every command's help. Hersir sets
  everything for a Codex run with `-c` (`cli.rs:236-257`). It still works in 0.175.0, but it is on its way out.
- `codex exec` has its own flags for most of it now: `-s/--sandbox`, `--add-dir`, `-C/--cd`, `--ignore-user-config`,
  `--ignore-rules`, `--ephemeral`, `--skip-git-repo-check`, `--json`, `-o/--output-last-message`, `-p/--profile`.
  `codex exec` also has `resume` and `fork`.
- `codex login status` prints "Not logged in" and exits with 1 without a login.
- `codex app-server` (marked experimental) speaks JSON-RPC on stdio. Its own schema (294 files for version 2) has, among
  others: the requests `thread/start`, `thread/resume`, `thread/fork`, `turn/start`, `turn/steer`, `turn/interrupt`,
  `thread/compact/start`, `model/list`, `account/read`, `account/rateLimits/read`, `mcpServerStatus/list`; the
  notifications `item/agentMessage/delta` (text as it is written), `item/started`, `item/completed`,
  `item/commandExecution/outputDelta`, `turn/completed`, `thread/tokenUsage/updated` (with `modelContextWindow`),
  `thread/compacted`, `account/rateLimits/updated`; and the server's questions `item/commandExecution/requestApproval`,
  `item/fileChange/requestApproval`, `item/permissions/requestApproval`, `mcpServer/elicitation/request`.
- `thread/start` takes `cwd`, `model`, `approvalPolicy` (untrusted, on-request, never, or a granular object; "on-failure"
  is gone), `sandbox` (read-only, workspace-write, danger-full-access), `baseInstructions`, `developerInstructions`,
  `config` and `ephemeral`. `turn/start` takes `threadId`, `input`, `model` and `effort`.
- A command approval is answered with `accept`, `acceptForSession`, `acceptWithExecpolicyAmendment`, `decline` or `cancel`.
- Without a login, `account/read` answers `{"account":null,"requiresOpenaiAuth":true}`, and `model/list` still answers.
  The models it lists: gpt-6.2-sol (default), gpt-6.2-astra, gpt-6.1-terra, gpt-6.1-sol, gpt-6-astra, gpt-6-sol,
  gpt-6-luna, gpt-5.6-sol, gpt-5.6-terra, gpt-5.6-luna, gpt-5.5. Their effort levels: low, medium, high, xhigh, max and
  (most) ultra. "minimal" is not among them any more, so the list in `clis.rs:16` is out of date.

**OpenCode 2.5.1 [V]**

- `opencode run [message…]` with `--format json`, `--session <id>` ("to continue, or to create if it does not exist"),
  `--continue`, `--fork`, `--model provider/model#variant`, `--agent`, `--auto` ("Auto-approve permissions that are not
  explicitly denied"), `--archived` and `--thinking`.
- OpenCode 2 runs a **background service** by default (`opencode serve --service`, one is running here on
  127.0.0.1:49374). Every command connects to it unless it gets `--standalone` ("Run with a private server instead of the
  background service"). With another home folder and without `--standalone`, even `opencode auth list` tried to start a
  second service on the same port and failed. So Hersir starts OpenCode with `--standalone`, always.
- `opencode auth list --format json --standalone` answers `[]` (exit 0) without a login.
- `opencode acp` starts an Agent Client Protocol server on stdio; it takes no `--standalone`. `opencode serve` has
  `--stdio`, `--port` and `--hostname`. `opencode mcp add <name> [--url] [--env] [--header] [--global] -- <command…>`.
- Its sessions are in `opencode.db` under `$XDG_DATA_HOME/opencode`.

**Gemini CLI 0.65.0 [V]**

- `--acp` ("Starts the agent in ACP mode"; `--experimental-acp` is deprecated), `--output-format text|json|stream-json`,
  `--approval-mode default|auto_edit|yolo|plan`, `--policy`, `--resume`, `--session-id`, `--list-sessions`,
  `--allowed-mcp-server-names`, `--include-directories`, `--skip-trust`. `--allowed-tools` is marked deprecated ("Use
  Policy Engine instead"); Hersir passes `--allowed-tools=web_fetch` (`cli.rs:443`).
- Its ACP `initialize` answers protocol version 1, `loadSession: true`, MCP over `http` and `sse` (stdio is always
  there in ACP), and four ways to sign in: `oauth-personal`, `gemini-api-key`, `vertex-ai`, `gateway`.
