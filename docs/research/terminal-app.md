# Hersir as a terminal app: the Chief in one pane, the board in another (research, 2026-12-07)

Status: research only, no code. Written by the R&D Agent for GA-403 on 7 Dec 2026, against `main` at `798f715e` (Hersir
0.22.2). It builds on `docs/research/terminal.md` (the in-app terminal: portable-pty and xterm.js),
`docs/research/claude-desktop-mcp.md` (the `hersir` MCP server in Claude Desktop) and `docs/research/hersir-cloud-personal.md`
(Remote and the PWA), and doesn't repeat them.

Legend: **[V]** = verified today, in the code (file and line) or in the primary source named (its link and the date read
are in §8). **[I]** = my judgement, or a fact I could not check (the reason is given).

Limits of this run: it may not start Hersir, Claude Code, tmux or any build, so nothing here was run or measured. What
only a run can settle is marked [I] and given to a card as a spike.

---

## 1. Summary

- **Feasible.** The engine (runs, the Chief's chat, board checks, 49 tools, kept calls) is in `src-tauri` files that don't import Tauri (§3.3).
- **Recommended, option D (§4):** one client API on the socket `hersir-mcp` already uses, built from Remote's allowlist and events.
  The desktop app serves it first; in phase 3 a headless `hersir-tui serve` serves the same API (a server, SSH).
- **The Chief on Claude Code CLI** works today with Claude Desktop's key ([V] in code, not tried). Better: Hersir starts
  `claude` in its own terminal, with a key bound to that process tree, and reads its transcript (or a hook) for kept calls and usage (§3.4, a spike).
- **Agents' runs stay headless:** the result line, refusals, limits and caps depend on it. Panes show their output (§3.6).
- **The TUI: ratatui** (Rust), sharing `gizai-core`'s types. Each view is its own program for tmux, Zellij, Herdr and Rex panes,
  and writes OSC 7501, the status sequence Herdr, Rex and Zellij read (§3.5, §3.6).
- **Size:** 11 cards, about 25 agent hours with QA; phase 1 (4 cards, about 8 hours) gives the Chief and a live board (§6). 7 open questions.

---

## 2. The project now

### 2.1 What Hersir does for its users

Hersir is a desktop app for one developer and a team of coding agents: clients, projects and cards on a board whose
columns decide which agent works a card; each card in its own git worktree; agents on Claude Code, Codex or Gemini,
headless, with limits; the Chief, a chat agent that runs the board for you; an Inbox of what needs you; Memory, Docs,
Usage and Settings; an Editor and terminals; and since 0.21, Remote (Hersir on your other computers) and a PWA
(`README.md`, `docs/features/*.md`, `docs/remote.md`). [V]

### 2.2 How it is built

| Part | What it is | Where |
|---|---|---|
| Desktop shell | Tauri `~2.12`, crate `gizai` (library `gizai_lib`), Rust 2024. 266 `#[tauri::command]`s, 183 in `commands.rs`. One instance per data folder. | `src-tauri/` (29,584 lines); `Cargo.toml:27`; lock `lib.rs:268-278`; single-instance plugin `lib.rs:696-711` |
| Engine in `src-tauri` | The run loop (`runs.rs`, 2,340 lines), the Chief's chat (`chat.rs`, 2,144), the board check (`board.rs`), the Chief's tools (`tools/`, 49 tools), kept calls (`pending.rs`), pull request checks (`pulls.rs`), questions to the Chief (`ask_lead.rs`). All on `AppState` (`lib.rs:64-130`). | `src-tauri/src/` |
| Core crates | `gizai-core` (SQLite store and rules, 19.5k lines), `gizai-agents` (CLIs, processes, git, worktrees, terminals, 19.8k), `gizai-docs` (Docs reference, 2.6k), `gizai-mcp` (MCP server and the `hersir-mcp` shim, 1.3k), `gizai-cloud-client` (Hersir Cloud, backups, Noise, 6.7k). None imports Tauri. | `crates/` |
| Screens | React 19, TypeScript, Vite. `src/api.ts` holds the commands (`invoke`) and 14 event listeners. 52k lines of TSX with tests. The PWA (`src/web`) reuses the screens over Remote. | `src/` |
| Data | One folder (`~/.local/share/hersir`, `~/Library/Application Support/Hersir`, `%APPDATA%\Hersir`): SQLite in WAL mode (`crates/gizai-core/src/db.rs:242`), run and chat logs, worktrees, the Chief's code copies, files. Secrets in the OS keychain. | `lib.rs:187-205` |
| Tests | `cargo test --workspace` (fake Claude Code scripts), `npm test` (Vitest), `scripts/ui-test.sh` (headless in cage), Playwright for the PWA. | `CLAUDE.md:39-46` |
| Release | `vX.Y.Z` tags on `production`; `install.sh`, `install.ps1`; `hersir` and `hersir-mcp` side by side. | `docs/RELEASING.md` |

### 2.3 What a terminal app touches

- **The socket** `hersir-mcp` dials (`src-tauri/src/mcp.rs`): user-only, a token on the first line, then MCP. Today it
  speaks only MCP: requests and answers, no events. [V `mcp.rs:280-330`, `crates/gizai-mcp/src/lib.rs:286-326`]
- **Remote's allowlist and events** (`src-tauri/src/remote/`): ~150 of the window's own commands that another client
  may call with every rule in force, and the 8 events the screens follow. Today they reach only paired devices over
  Hersir Cloud's relay. [V `dispatch.rs:242-401`, `events.rs:29-30`]
- **The engine's start** (`lib.rs:738-933`): the loops (runs every minute, board check, PR check, backups, updates) run
  inside Tauri's `setup`. A headless Hersir needs them without Tauri.
- **The Chief's tools** and Claude Desktop's key (`src-tauri/src/tools/mod.rs`, `src-tauri/src/claude_desktop.rs`).
- Not touched: the UI's screens, the database's tables, the agents' prompts.

---

## 3. The feature

### 3.1 What it should do

From the card: everything Hersir does should also work from a terminal, in the style of tmux and Herdr: the Chief in one
terminal, all the cards and their agents in another, and the Chief and agents run more directly on Claude Code CLI. The
desktop app stays and keeps growing. Some things may change to fit a terminal; every core feature has to be there.

What "be there" means below: **same** (the terminal does what the window does, in its own form), **adapted** (it works,
but differently: the table says how), or **handed off** (the terminal opens `$EDITOR`, the browser, the system's viewer or
the desktop app, and says why).

### 3.2 Feature inventory (question 1)

Every core feature of Hersir 0.22.2, from `docs/features/*.md`, `docs/remote.md` and `docs/settings.md`, checked against
the code. "Where" names the code that does it; the command names are the window's (`src/api.ts`), which the TUI would
call. Phase is the phase of §3.9 that brings it to the terminal.

**Teams, boards and columns** (`docs/features/board.md`)

| Feature | Where | Terminal form | Verdict | Phase |
|---|---|---|---|---|
| Several teams, the Team select | `crates/gizai-core/src/team.rs`; `list_teams`, `get_team` | `t` picks the team in the board's header; with one team, nothing shows | same | 1 |
| Columns: Auto or Manual, next column, agents on a column | `crates/gizai-core/src/columns.rs`, `workflow.rs`; `set_column`, `add_column_agent` | Columns side by side, `A`/`M` after the name; Team → Workflow is a list: `J`/`K` reorder, `a` add, `n` next column, `+` agent | adapted (drag becomes keys) | 2 |
| Add, rename, remove a column (move its cards) | `add_state`, `rename_state`, `column_removal`, `remove_state` | Same list, with the window's question before a removal | same | 3 |
| Board and list (Ctrl+B), filter, search, sort, group, people and labels | `src/pages/TasksPage.tsx`; `list_tasks` | `b` switches board and list; `/` filters by id, title, label, person; `s` sorts | adapted | 1 |
| Move all in Deploy, Archive all in Done, tick cards, Undo | `move_tasks`, `archive_tasks`, `restore_tasks` | `Space` ticks, `M`/`A` in Deploy/Done with the same question; Undo (`u`) for 8 s | same | 2 |
| Labels: create, rename, recolour, remove | `crates/gizai-core/src/labels.rs`; `save_label` | Label list in the team screen; colour from Hersir's label palette | same | 3 |
| Team page: org chart, branches, agents per role | `src/pages/TeamPage.tsx`; `add_branch` | A tree (`Chief → Development → Backend Agent`) | adapted | 3 |
| Team templates: export, import | `crates/gizai-core/src/templates.rs` | Export to a file path, import from one | adapted | 3 |

**Cards** (`docs/features/board.md`, `chief.md`, `testing.md`)

| Feature | Where | Terminal form | Verdict | Phase |
|---|---|---|---|---|
| Fields: title (one line, ≤200), description, acceptance criteria, assignee, project | `crates/gizai-core/src/tasks.rs`; `create_task`, `update_task` | A form for short fields; description and criteria open in `$EDITOR` as Markdown, saved on exit (the window's refusals show under the field) | adapted | 2 |
| Labels, priority | `set_task_labels`, `update_task` | Pickers (`l`, `p`) | same | 2 |
| Builds on, Needed by, "Waits for GA-226" | `crates/gizai-core/src/builds_on.rs`; `add_builds_on` | `Waits for GA-226` badge on the card; Builds on picker finds by id or title as @ does | same | 2 |
| Holds (blocked, stalled, needs a decision, waiting for your OK), Clear hold | `tasks.rs`, `questions.rs`; `update_task` | Gold `◆` and the reason; `h` clears a hold, as the card's Clear hold | same | 2 |
| Archive, the bin, Restore | `archive_task`, `list_archived_tasks`, `restore_task` | `x` archives in Done; `:bin` lists archived cards with Restore | same | 2 |
| Move a card (drag) | `move_task` | `m` opens a column picker; `<` and `>` move to the column before or after | adapted | 2 |
| Properties: Screenshots before Review, Testing on or off | `update_task` | Toggles in the card's Properties | same | 2 |

**A card's page** (`docs/features/board.md`, `editor-and-terminal.md`, `screenshots.md`, `testing.md`)

| Feature | Where | Terminal form | Verdict | Phase |
|---|---|---|---|---|
| Comments, with Markdown and @ links | `crates/gizai-core/src/comments.rs`; `list_comments`, `add_comment` | Rendered Markdown; `C` writes one in a box (Ctrl+Enter posts) or in `$EDITOR` for a long one; `@` completes ids | adapted | 1 read, 2 write |
| Activity | `task_activity` | A tab | same | 1 |
| Runs: history, reason, trigger, commits; live output | `src-tauri/src/runs.rs`; `list_runs`, `run_events`, `live_runs`, event `run-events` | Runs tab; Enter on a live run opens its live pane (§3.5) | same | 1 |
| Run, Stop, Continue with a note, Run this for me → Done, continue | `start_run`, `stop_run`, `continue_run`, `continue_after_run_for_me` | `r`, `s`, `c` (a one-line note box), `D` | same | 2 |
| Open interactively (`cd <worktree> && claude --resume <id>`) | `src/lib/runs.ts:30`, `RunPanel.tsx:153` (copies the line) | `i` opens it in a new multiplexer pane, or prints the line to copy | same, better | 2 |
| Changes: files and every diff, n/p, a run's own changes | `src-tauri/src/changes.rs`; `card_changes`, `card_file_diff`, `run_changes` | File list and a coloured unified diff, `n`/`p`; `o` pipes it to `$GIT_PAGER` (delta, less) | adapted | 2 |
| Pull request: link, Open pull request, QA's verdict, the PR check | `src-tauri/src/pulls.rs`; `open_pull_request`, `check_pull_request` | Shown on the card; `o` opens the PR in the browser | same (browser for the PR) | 1 |
| Screenshots tab | `src-tauri/src/screenshots.rs`; `list_screenshots`, `screenshot_bytes` | Inline in kitty, Ghostty, WezTerm and sixel terminals; elsewhere a list, Enter opens one in the system's viewer (§3.5) | adapted / handed off | 2 |
| Files on a card, project or client | `crates/gizai-core/src/files.rs`; `add_files`, `list_files`, `open_file` | Add by path (with completion); Enter opens with the system's app | adapted | 3 |
| Work on a card yourself: Open in editor, Commit…, Push, Hand over | `src-tauri/src/hand.rs`; `start_by_hand`, `hand_commit`, `hand_push`, `hand_over` | `E` opens the worktree in `$EDITOR` in a new pane; `:commit`, `:push`, `:hand-over` as keys | handed off (`$EDITOR`) + same | 3 |

**Agents** (`docs/features/cli.md`, `tools.md`, `memory.md`)

| Feature | Where | Terminal form | Verdict | Phase |
|---|---|---|---|---|
| The form: name, role, model, effort, instructions | `crates/gizai-core/src/team.rs` (`AgentInput`); `add_agent`, `update_agent` | A form; instructions in `$EDITOR` | adapted | 3 |
| Runs on (CLI and account) | `src-tauri/src/clis.rs`; `list_clis` | A picker | same | 3 |
| Permissions: allowed commands, permission mode, folders | `update_agent`, `check_agent_folders` | A list editor, one rule per line, the same refusals ("isn't one rule") | adapted | 3 |
| Tools: MCP servers, web, browser, built-in tools, slash commands, trusted sources | `src-tauri/src/mcp_servers.rs`; `agent_mcp`, `save_agent_mcp`, `agent_cli_tools` | Switch lists with each tool's risk | adapted | 3 |
| MCP servers and their sign-ins | `save_mcp_server`, `list_mcp_tools`, `import_mcp_servers`, `mcp_sign_in` | List and form; Sign in opens the browser, as now. Over SSH the browser is on another computer: the sign-in's address is printed, and its return to 127.0.0.1 only works with a forwarded port | adapted / handed off (browser) | 3 |
| Budgets, cards at once, pause | `crates/gizai-core/src/limits.rs`; `set_agent_status`, `agent_stats` | Fields; `P` pauses | same | 3 |
| Memory per agent, Shares memory with | `team.rs` | A field | same | 3 |

**Runs** (`docs/features/board.md`, `tools.md`, `testing.md`)

| Feature | Where | Terminal form | Verdict | Phase |
|---|---|---|---|---|
| When agents start: Auto columns, Run, runs at once, memory and CPU caps, test runs at once | `runs.rs:808`, `runs::pull`, `run_memory.rs`, `run_cpu.rs` | Unchanged: the engine starts runs; the TUI shows "Waiting: this computer is busy" and the like on the card | same | 1 |
| Limits: time, tool calls, spending per run, monthly budget | `runs.rs`, `limits.rs` | Shown in the live run's header (`41 of 600 tool calls`) | same | 1 |
| Worktrees: one per card, warm start, push after every run, PR after QA | `crates/gizai-agents/src/worktree.rs`, `runs.rs:2050` | Unchanged; the card shows "Hersir pushed `<branch>` (3 commits)" | same | 1 |
| The nudge, refused calls | `runs.rs:2176`; "Refused in this run" | In the live pane, `✗ Refused:` lines | same | 1 |
| Old worktrees (Settings → Data) | `src-tauri/src/worktrees.rs` | A list with Remove and Remove anyway | adapted | 3 |

**The Chief's chat** (`docs/features/chief.md`, `inbox.md`)

| Feature | Where | Terminal form | Verdict | Phase |
|---|---|---|---|---|
| Threads, Recent (30), Archive with search | `src-tauri/src/chat.rs`, `crates/gizai-core/src/chat.rs`; `list_chat_threads`, `search_chat_threads` | A chat list pane; `/` searches the Archive | adapted | 2 |
| The answer as it is written, tool lines | event `chat-events` | Streamed into the chat pane, Markdown rendered | same | 2 |
| The queue: edit, remove, Send now | `chat_queue`, `edit_queued_chat`, `send_chat_queue` | Queued messages under the input, `e`/`d`, `Ctrl+S` Send now | same | 2 |
| Pins | `pin_chat`, `pinned_chats` | `P` pins; Pinned above Recent | same | 2 |
| Files: Add files, drop, paste an image | `send_chat` (`files`), `check_files`, `paste_clipboard_image` | `Ctrl+O` adds a file by path; a pasted image comes from the clipboard of the computer Hersir runs on (local only: over SSH there is none) | adapted | 2 |
| @ links (tasks, projects, clients, agents, people, docs) | `item_id`; `src/lib` mention code | `@` opens a completion list; a link shows as the item's id and name in the link colour; Enter on it opens the card beside the chat | adapted | 2 |
| Kept calls: Approve, Discard, Approve all, with previews | `src-tauri/src/pending.rs`; `pending_actions`, `approve_pending_action(s)`, `discard_pending_action` | Under the answer, each call's preview with `a`/`d`, `A` for all; also in the Inbox | same | 2 |
| Marked chat ("This chat used …"), Waiting for your OK with OK | `chat.rs:380` (`mark_outside`); `update_task` `clear_hold` | The same line above the input; `OK` per card | same | 2 |
| Runs on per chat, Answer on another account | `set_chat_cli`, `answer_chat_on` | A picker under the input | same | 2 |
| Open in terminal under an answer | `src/components` (the answer's folders) | Opens a shell in the named folder in a new multiplexer pane or window (`tmux split-window -c`, `zellij run --cwd`); never types anything. Without a multiplexer it prints `cd <folder>` | adapted | 2 |
| Cards beside the chat, terminal beside the chat | Chat's side panel | The card pane beside the chat pane; terminals are the multiplexer's | adapted / handed off (multiplexer) | 2 |
| Limits per answer | `runs::Settings` | Unchanged | same | 2 |
| The Chief on Claude Code CLI | new (§3.4) | A pane with interactive `claude` and Hersir's tools | new | 1 |

**The board check, the Inbox, Memory, Docs, clients and projects**

| Feature | Where | Terminal form | Verdict | Phase |
|---|---|---|---|---|
| The board check (heartbeat), every N minutes | `src-tauri/src/board.rs:124`, the minute tick `lib.rs:923-931` | Runs in Hersir as now (desktop or `hersir-tui serve`), whoever watches; its Question and Approval chats land in the Inbox | same | 1 |
| Agents ask the Chief first | `src-tauri/src/ask_lead.rs` | Unchanged; "With the Chief" on the card | same | 1 |
| The Inbox: chats that wait, Run this for me, held cards, Review and Deploy | `src-tauri/src/notifications.rs`, `TasksPage` `inboxFor`, tool `read_inbox` | A pane and a count in the status bar (§3.5) | same | 1 |
| Desktop notifications | `notifications.rs:434` (`real`) | From the desktop app while it runs. From `hersir-tui serve`: the terminal's bell and a desktop notification through the terminal (OSC 9 or OSC 777, where the terminal supports it), agent status by OSC 7501 for Herdr, Rex and Zellij, and phone pushes (GA-399) when Remote is on | adapted | 1 (status), 3 (serve) |
| Memory: folders, search, read, edit, wikilinks, backlinks | `crates/gizai-core/src/memory.rs`; `memory_notes`, `memory_search`, `memory_create`, `save_doc` | Tree and search; a note rendered; `e` edits it in `$EDITOR` (saved with its version, as the window's editor) | adapted | 3 |
| Memory's Graph | `src/pages/MemoryPage.tsx` | Opens the desktop app's Memory page | handed off (desktop) | 3 |
| Docs page (Reference, Guides, API, Changelog, Decisions, MCP) | `crates/gizai-docs`, `src-tauri/src/devdocs.rs`, `docs_server.rs` | `:docs GA` opens the page in the browser, as Open in browser does now (`docs_serve` on 127.0.0.1; over SSH, a forwarded port) | handed off (browser) | 3 |
| A project's docs (write, read, versions) | `crates/gizai-core/src/docs.rs`; `get_doc`, `save_doc`, `doc_versions` | Rendered; edit in `$EDITOR` | adapted | 3 |
| Clients and contacts | `crates/gizai-core/src/clients.rs` | List and form | adapted | 3 |
| Projects: form, repository, folder, setup commands, preview, Chief may merge, team move, time tracking | `crates/gizai-core/src/projects.rs`; `save_project`, `project_team_move`, `project_time` | Form; time tracking as a table | adapted | 3 |
| People | `crates/gizai-core/src/users.rs` | List | same | 3 |

**Usage and subscription limits** (`docs/features/cli.md`)

| Feature | Where | Terminal form | Verdict | Phase |
|---|---|---|---|---|
| Usage: tokens and API cost per day, agent, project, the Chief on its own line | `crates/gizai-core/src/usage.rs`; `usage_summary` | A table with a bar per day (ratatui's `BarChart`) | adapted | 3 |
| Subscription limits per account (session, weekly, Fable; Codex's windows) | `src-tauri/src/limits.rs`; `subscription_limits` | Gauges, amber from 80%, red when reached; also a short form in the status bar | same | 1 |

**Settings** (`docs/settings.md`)

| Feature | Where | Terminal form | Verdict | Phase |
|---|---|---|---|---|
| General: Quit, Editor folders, Data | `runs::Settings` (`runs.rs:407`) | Form; "Quit" stops the service (headless) | adapted | 3 |
| Updates | `src-tauri/src/update.rs` | The status bar says an update is there; the desktop app installs it. `hersir-tui serve` says so in its log and the TUI's status bar; installing stays the desktop app's or `install.sh`'s until a card adds an update to `serve` | handed off (desktop) / adapted | 3 |
| Backups: folder, when, keep, Back up now, Restore | `src-tauri/src/backups.rs`, `restore.rs` | Settings and Back up now in the TUI; Restore needs a restart of the program that owns the data: the desktop app's, or `hersir-tui serve`'s | adapted | 3 |
| Appearance: font, text sizes, theme, density, glass | `src/lib/appearance.ts` | The terminal's own font; the TUI has dark, light or the terminal's 16 colours (§3.5) | handed off (terminal) / adapted | 1 |
| Notifications | `notifications.rs` | Switches | same | 3 |
| Agents and runs: Coding CLIs, runs, memory and CPU, Pause all, memory, Ask the Chief first, Screenshots | `clis.rs`, `runs.rs`, `run_memory.rs` | Forms; Pause all as `:pause` | adapted | 3 |
| MCP servers, the built-in browser | `mcp_servers.rs` | As in Agents above | adapted | 3 |
| Claude Desktop: Connect, Connect again, Disconnect | `src-tauri/src/claude_desktop.rs` | The same three, plus Claude Code CLI as a client (§3.4) | same | 1 |
| GitHub and Bitbucket: gh status, Push over, Check connection, Log in with GitHub, Bitbucket login | `github.rs`, `bitbucket.rs` | Status and Check; gh's login shows its code and opens the browser; the Bitbucket token typed in a hidden field into the keychain | adapted | 3 |
| Hersir Cloud: sign-in, recovery code, Cloud Backup, Restore from Hersir Cloud | `src-tauri/src/cloud.rs`, `crates/gizai-cloud-client` | Sign-in opens the browser (or prints its address over SSH); the recovery code shown once with Save as file | adapted | 3 |
| Remote: Use from other devices, Add a device (QR code and `HP-` code), devices, Last actions, Remove | `src-tauri/src/remote/` (`docs/remote.md`) | The switch and the list; the QR code drawn with Unicode half blocks, the `HP-` code beside it | adapted | 3 |
| Remote: another computer's projects (the desktop as a device) | `remote/forward.rs` | Out of the TUI's first phases: a TUI talks to the Hersir on its own computer (§3.7); use the desktop app or the PWA for another host | handed off (desktop, PWA) | — |
| Pushes to the phone | `remote/push.rs` | Unchanged (the host sends them) | same | — |
| The window and the tray | `lib.rs:532-577` | No tray in a terminal; `hersir-tui serve` runs as a user service (§5) | not applicable | 3 |

**The Editor, the Terminal and Onboarding** (`docs/features/editor-and-terminal.md`, `docs/install.md`)

| Feature | Where | Terminal form | Verdict | Phase |
|---|---|---|---|---|
| The Editor: tree, tabs, save, Go to file, search, Open in | `src-tauri/src/editor.rs`, `crates/gizai-agents/src/editor.rs` | `$EDITOR` (Neovim, Helix, Micro…) in a new pane, in the project's folder or a card's worktree. The read-only rule while an agent works stays: the TUI refuses to open a worktree an agent works in, with the window's sentence | handed off (`$EDITOR`) | 2 |
| Behind main, Fetch, Update | `editor_main`, `editor_fetch`, `editor_update` | "3 behind" on the project's row; `U` updates with the same rules | same | 3 |
| Terminals (sidebar, own page, layouts, in the Chat) | `src-tauri/src/terminal.rs`, `crates/gizai-agents/src/terminal.rs` | The multiplexer's panes and the terminal's own tabs. Hersir's own terminals stay the desktop app's; `hersir attach <id>` can show one in a pane (§5.3) | handed off (multiplexer) | 2 |
| Onboarding: first screen, CLIs, welcome chat, Restore from Hersir Cloud | `src-tauri/src/onboarding.rs`, `src/pages/OnboardingPage.tsx` | `hersir-tui serve` on an empty data folder asks the same steps as text prompts; with the desktop app installed, onboarding stays there | adapted | 3 |
| The tour | `src-tauri/src/tour.rs` | `?` shows the keys instead | not applicable | — |
| Search and the command palette (Ctrl+K) | `src/components` | `:` or `Ctrl+K` opens a palette of commands and items | adapted | 1 |

What this adds up to: of ~75 rows, about 35 are **same**, 32 **adapted**, and 8 **handed off**, all for a clear reason
(a rich editor, a browser page, an image viewer, a graph). Nothing core is left out. [I: my count of the rows above]

### 3.3 Where the logic lives (question 2)

**The crates** hold the data and the parts that start programs; **`src-tauri`** holds the engine that ties them into
Hersir's behaviour, and the Tauri adapter around it.

| Part | What a terminal client needs from it | Tied to Tauri or the webview? |
|---|---|---|
| `gizai-core` | Its model types (`Task`, `TaskFilter`, `Project`… in `crates/gizai-core/src/model.rs`, `ChatMessage` in `chat.rs:68`) to decode answers. Only through Hersir, never its own database connection (§4, option C). | No: "Never imports Tauri" (`crates/gizai-core/src/lib.rs:1`). [V] |
| `gizai-agents` | Nothing directly. Its `terminal.rs` (portable-pty) is what Hersir uses to host the Chief's interactive Claude Code (§3.4). | No (`crates/gizai-agents/src/lib.rs:1-6`). [V] |
| `gizai-docs` | Nothing: the Docs page is handed to the browser. | No. [V] |
| `gizai-mcp` | Its socket code: the hello line (`lib.rs:328-337`), the Windows pipe's user checks (`lib.rs:339-…`), and the shim. The client API reuses the same socket. | No. [V] |
| `gizai-cloud-client` | Nothing for a local TUI. | No ("No Tauri", `lib.rs:1-2`). [V] |
| `src-tauri` engine: `runs.rs`, `chat.rs`, `board.rs`, `ask_lead.rs`, `pending.rs`, `pulls.rs`, `tools/*` (49 tools), `mcp.rs`, `code.rs`, `mcp_servers.rs`, `memory.rs`, `limits.rs`, `clis.rs`, `restore.rs`, `update.rs`, `remote/{events,noise,pairing,doorbell,files,push}.rs` and 20 more | Everything a user does goes through these. A client needs them to *run somewhere*: in the desktop app now, in `hersir-tui serve` later. | **No: none of these files imports Tauri** (`grep -L "tauri::\|AppHandle"` over `src-tauri/src`: 44 of the 68 files). They work on `AppState` and tell screens what changed through one callback, `AppState::notify` (`lib.rs:107`, GA-344). [V] |
| `src-tauri` adapter: `commands.rs`, `editor.rs`, `terminal.rs`, `screenshots.rs`, `changes.rs`, `devdocs.rs`, `cloud.rs`, `remote/mod.rs`, `remote/dispatch.rs`, `remote/forward.rs` | The commands' *bodies* (what each of the 266 does). The TUI needs those bodies; it can't call them as they are written. | **Yes, thinly.** A command takes `State<'_, AppState>` and often `AppHandle<Rt>`, but uses the handle only to tell the window (`changed`, `commands.rs:22-26`, which only calls `st.notify`), to open a file or URL (`commands.rs:459`), or to quit (`:1070`). The bodies run on `tauri::async_runtime` (`commands.rs:30-33`), which is tokio. Remote's dispatch calls these commands with `app.state()` (`dispatch.rs:227-238`), so it needs an `AppHandle` too: in tests, Tauri's mock runtime. [V] |
| `src-tauri` app: `lib.rs` (`AppState`, `open_data`, `run`, the loops in `setup`), `notifications.rs`, `quit.rs`, `logs.rs`, `backups.rs`, `glass.rs`, `navigation.rs`, `tour.rs`, `unsaved.rs`, `pasted.rs`, `paste_guard.rs`, `webview_storage.rs` | The loops (runs every minute, the board check, PR checks, backups, updates, Remote) must run wherever the engine runs. | **Yes.** The loops start in Tauri's `setup` (`lib.rs:738-933`); `AppState` holds `notifications::Desktop` (Tauri's notification plugin and the window, `notifications.rs:434-455`); the single-instance plugin, tray, menu, window and webview are Tauri's. The data folder's lock (`lib.rs:268-278`) and `open_data` are not. [V] |
| `src/` (React) | Nothing: a TUI is a second screen, not a port of these files. Their *contracts* (command names, argument names, event payloads) are what it shares, as the PWA does (`src/web/client.ts`). | Yes (the webview). [V] |

So: **the logic a terminal client needs is not tied to Tauri, only its doorway is.** Three things are: the commands'
signatures, the start of the loops, and desktop notifications. That is what options A and D below change, and why it is
smaller than "266 commands" sounds.

### 3.4 The Chief in a terminal (question 4)

There are two ways to have the Chief in a terminal pane, and the TUI should offer both:

1. **Hersir's own Chief chat, in the TUI's chat pane.** The chat stays what it is: Hersir runs each answer as a headless
   `claude -p` turn (`src-tauri/src/chat.rs:1471-1549`), and the pane is one more screen of it, like the PWA's. Every
   feature of the chat is kept (the "same" rows of §3.2). This is phase 2.
2. **The Chief on Claude Code CLI**: interactive `claude` in a pane, with Hersir's tools through the `hersir` MCP server,
   as Claude Desktop has them (`docs/features/claude-desktop.md`). This is what Jefsev asked for ("run it using Claude Code
   CLI … like herdr does"), and it is phase 1.

#### What works today, through the `hersir` MCP server

- **Claude Code CLI can already use Claude Desktop's key.** Connect (Settings → MCP servers → Claude Desktop) mints a
  lasting token whose scope is exactly `{"client": "claude-desktop"}` (`src-tauri/src/claude_desktop.rs:74-76`, `:110`) and
  gives an entry that starts `hersir-mcp --desktop` with `HERSIR_SOCKET` and `HERSIR_TOKEN`. Hersir decides what a
  connection gets from the token's scope alone (`tools/mod.rs:54-56`, `mcp.rs:297-326`), not from which program connects.
  So the same entry in Claude Code's settings (`claude mcp add-json hersir '<the entry>' --scope user`, or a file given
  with `--mcp-config`) gets Claude Code the 50 tools Claude Desktop gets: `get_chief_brief`, `ask_chief`, `chief_reply` and
  the Chief's 49 tools but `start_chat` and `update_checkout` (`tools/mod.rs:713-719`). **[V] in the code; not tried** (this
  run may not start Claude Code, and `CLAUDE.md:29` forbids writing in `~/.claude`).
- `--desktop` mode is right for an interactive session too: the shim keeps running, answers `hersir_status` while Hersir is
  closed and connects when it opens (`crates/gizai-mcp/src/desktop.rs:1-13`). [V]
- Claude Code loads an MCP server's tool names and its `instructions` at the start (code.claude.com/docs/en/mcp, §8), and
  Hersir's `initialize` answer carries instructions (`crates/gizai-mcp/src/lib.rs:213`). A Claude Code session that reads
  `get_chief_brief` first works by the Chief's instructions, as Claude Desktop does. [V the docs and the code; I that the
  model reads the brief unprompted: Claude Desktop needs the same nudge]
- MCP Apps' views (the board, a card and the thread inside Claude Desktop's chat, GA-343) don't show: Claude Code is a
  terminal. Hersir sends them only to a client that declares the extension (`crates/gizai-mcp/src/lib.rs:112-133`), so
  Claude Code gets the tools and answers in words. [V the code; and Claude's MCP Apps docs say Claude Code "calls the tool
  as text and doesn't render the UI", §8]

What is wrong with that rough form, and why phase 1 should not stop there:

- **One key for two apps.** Claude Desktop and Claude Code share it: Connect again ends both, and every message reaches
  Hersir's chat as "From Claude Desktop". [V `claude_desktop.rs:137-139`, `tools/desktop.rs:68-87`]
- **Every Claude Code session gets the Chief's powers**, in any folder, with a user-scope entry: also a session you started
  on a client's repository that read a web page. Hersir's own agent runs don't, because they always run with
  `--strict-mcp-config` (`crates/gizai-agents/src/claude.rs:84`). [V]
- **The key sits in a file every program of yours can read** (`~/.claude.json` for a user-scope server), as Claude
  Desktop's does in its settings (`docs/features/claude-desktop.md:89-96`). [I for the file: Claude Code's documented place
  for user-scope servers]

#### The recommended form: Hersir starts the Chief's Claude Code itself

`hersir-tui` asks Hersir to start the Chief in one of Hersir's own terminals (`crates/gizai-agents/src/terminal.rs`,
portable-pty, the same sessions the Terminal page has), and shows that terminal in its pane (§5.3). Hersir starts:

```sh
claude --session-id <new id> \
       --mcp-config <data>/chat/<run>.mcp.json --strict-mcp-config \
       --append-system-prompt "<the Chief's brief: chief_brief_line + its instructions>" \
       --allowedTools mcp__hersir__get_overview,… (the tools that only read) \
       --add-dir <data>/code/<KEY> …  (the Chief's copies of the code)
```

in `<data>/lead`, on the account the user picks (Runs on: the Coding CLI entry's `CLAUDE_CONFIG_DIR` and lines), with the
`hersir` server being `hersir-mcp` with a key **minted for that terminal and bound to its process tree**, as each chat turn's
is (`mcp::expect_turn` and `bind_turn`, `src-tauri/src/mcp.rs:262-269`; GA-266). The MCP config file is deleted once Claude
Code's servers started, as a run's is (`docs/features/cli.md:34`). On Unix a turn's tree is a process group
(`Tree::contains` compares `getpgid`, `crates/gizai-agents/src/os.rs:264-273`); a pseudo-terminal's first program leads a
group of its own, and the `hersir-mcp` it starts stays in it, so the same check fits. On Windows it is the terminal's Job
Object, which Hersir's terminals already have. [I: design; each piece exists, the combination is new]

What that gives over the rough form: a key of its own that dies with the session (no file holds it for long); only this
session has the Chief's tools; Hersir knows the session id, so it can read the session's transcript as it reads a chat
turn's stream, for the marks and usage below; and Hersir can stop it (`Tree::end`) when you quit.

#### What changes against Hersir's own chat, item by item

| Item | Hersir's chat today | The Chief on Claude Code CLI (recommended form) | Verdict |
|---|---|---|---|
| **Kept calls, and Approve after a tool from outside Hersir** | Hersir reads each answer's stream, sees every tool the Chief used, and once one came from outside Hersir it marks the chat for good: from then on the Chief's changes wait under the answer for Approve (`chat.rs:223-251`, `:283-327`, `:380-393`; `pending.rs`). [V] | Claude Desktop's model applies to the rough form: Hersir can't see what else the client used, so nothing is kept, and the client's own Allow prompt is the check (`tools/mod.rs:213-230`). [V] In the recommended form Hersir picks `--session-id`, so it can tail the session's transcript (`<CLAUDE_CONFIG_DIR>/projects/<folder>/<session>.jsonl`) and mark the terminal's own chat thread as `chat.rs` does; each Hersir call carries Claude Code's tool-use id (`_meta` `claudecode/toolUseId`, `tools/mod.rs:118`), which `wait_shown` already matches against a stream. A marked session's changes are then kept for Approve in that thread, and Approve and Discard work from the TUI's Inbox and the desktop app. [I: the transcript's place and format are Claude Code's, not documented as an API; a spike must check that a tool use is in the transcript before its MCP call arrives. Claude Code's hooks page itself warns that the transcript may lag the latest messages, so the spike may well end on the fallback: a `PreToolUse` hook, which runs before each tool and gets `session_id` and `transcript_path` with every hook's input ([V] the hook and the fields, code.claude.com/docs/en/hooks, §8)] | adapted (needs the spike) |
| **The queue** | Messages typed while the Chief answers wait in Hersir's queue, edit, remove, Send now (`chat_queue`). [V] | Claude Code's own: you can type while it works. Hersir's queue doesn't apply to this pane. Messages sent with `ask_chief` from elsewhere still queue in Hersir's chat. [I: Claude Code's behaviour, not checked in a run] | lost (Claude Code's own instead) |
| **Threads** | Each chat is a thread, with Recent and Archive. [V] | One Claude Code session per pane. Hersir keeps one thread per Chief terminal ("Chief in the terminal, 7 Dec 14:02") holding its marks, kept calls and a line per message, so Archive finds it; the conversation's own text stays in Claude Code's transcript. `claude --resume` (Claude Code's picker) changes sessions inside the pane: Hersir learns the new id from the transcript folder or a `SessionStart` hook, or refuses the session's key after a switch. [I] | adapted |
| **Pins** | Pin to the top. [V] | The terminal's thread can be pinned like any chat; Claude Code's sessions themselves have no pins. | adapted |
| **Files** | + adds files; a pasted image becomes a file; Word and Excel get readable copies (`chat.rs:796-905`). [V] | Claude Code reads files by path itself, in its folder and `--add-dir`s, and takes pasted images. Hersir's readable copies (Word, Excel, Pages) don't happen: name a PDF or `.md` instead, or attach the file to a card with `attach_file` and read its `readable_path` (`get_task`). `attach_file` takes only files inside the Chief's copies of the code (`docs/features/claude-desktop.md:52`), as for Claude Desktop. [V for the rule; I for Claude Code's paste] | adapted |
| **Runs on (accounts)** | A picker under the input moves the chat to another account; a usage limit offers Answer on another account, with a handover prompt (`chat.rs:1004-1033`, `:1216`). [V] | The TUI starts the pane on the account you pick (the Coding CLI entry's environment). Switching means a new session on the other account: Claude Code's sessions live in their account's folder, so `--resume` across accounts doesn't carry over. Hersir can start the new one with the same handover prompt. [I] | adapted |
| **Usage counting** | Each turn's `result` line gives tokens and cost, counted under the Chief's line in Usage; rate-limit events feed Subscription limits (`chat.rs:1644`, `limits::from_claude`). [V] | Without a stream, Hersir reads usage from the transcript (each answer's `usage`) or from Claude Code's status line, which gets `cost.total_cost_usd` and, for Pro and Max, `rate_limits.five_hour` and `seven_day` with `used_percentage` and `resets_at` (code.claude.com/docs/en/statusline, §8). A status line command of Hersir's (`hersir-mcp --status-line`) can pass that JSON on and print a short line. [V the status line's fields; I the design] | adapted |
| **Open in terminal** | A button under an answer that asks you to run commands opens a terminal in the named folder (`docs/features/editor-and-terminal.md:60`). [V] | Claude Code has its own `!` prefix to run a command yourself, in the session; and the TUI opens a pane in a folder with a key (§3.6). No button under a Claude Code answer: Hersir doesn't draw that pane. | adapted |
| **Links to cards** | @ chips open the card beside the chat (GA-259). [V] | Plain ids in Claude Code's text (GA-12). The TUI's card pane follows: `g` then an id opens it. Claude Code shows Markdown links as terminal hyperlinks where the terminal supports OSC 8; a `hersir://card/GA-12` link would open the card only with a handler registered for that scheme, which Hersir doesn't have. [I] | adapted |
| **The heartbeat (board check)** | Every N minutes, inside Hersir (`board.rs:124`, `lib.rs:923-931`). [V] | Unchanged: it runs where Hersir runs, whatever pane is open. Its Question and Approval chats land in the Inbox; the Claude Code Chief sees them with `read_inbox` and can answer through `ask_chief`. [V the tools] | same |
| Limits per answer | 15 minutes and 60 tool calls per answer (`docs/features/chief.md:176-180`). [V] | An interactive session has no per-answer limit; you are there and press Esc. Hersir can still end the session (`Tree::end`). | adapted |
| Trust per source (Allow or Ask for my OK) | Per MCP server, the browser and Web in the Chief's form (GA-271). [V] | The same `Trusted` list decides which tools in the transcript mark the thread. [I: follows from the design above] | same (with the spike) |
| `start_chat`, `update_checkout` | The Chief's tools. [V] | Refused as for Claude Desktop (`tools/mod.rs:188`), until the terminal's thread can hold `update_checkout`'s result message. [V] | as Claude Desktop |
| Holds only you clear | "Only the user takes this hold off, on the card" (`docs/features/chief.md:77`). [V] | The same rule, as for Claude Desktop: the Claude Code Chief can't clear them; the TUI, which is you, can (§3.8). [V] | same |

Telling the Chief's pane that something happened: Claude Code's **channels** let an MCP server push events into a running
session, both ways, so Hersir could put "GA-12 needs you" straight into the Chief's Claude Code. They are a research
preview: started with `--channels`, only allowlisted plugins can register, they need a claude.ai or Console login
(not Bedrock, Google Cloud or Foundry), and Team and Enterprise organisations must turn them on (code.claude.com/docs/en/channels,
§8, [V]). So the plan doesn't rest on them: the heartbeat's Question and Approval chats land in the Inbox, the TUI's
status bar shows them, and the Chief reads them with `read_inbox`. Once channels leave the preview, a card can add one.

What it costs: each message uses Claude once, on the account of the pane (Hersir's chat also uses Claude once per
answer). `ask_chief` from the pane uses it twice, as from Claude Desktop (`docs/features/claude-desktop.md:74`). [V]

### 3.5 The board, a card and runs in a terminal (question 5)

#### The library: ratatui

| | ratatui on crossterm (Rust) | Bubble Tea, Lip Gloss, Glamour (Go) | Ink (TypeScript, React) |
|---|---|---|---|
| Version | ratatui 0.30.2 (19 Jun 2026; no 1.x yet); crossterm 0.29.0 (5 Apr 2025) | Bubble Tea v2.2.0 (26 Nov 2026; v2 since 24 Feb 2026, `charm.land/bubbletea/v2`); Lip Gloss v2.1.1; Glamour v2.1.0 | 8.0.0 |
| Licence | MIT; MIT | MIT, all three | MIT |
| Upkeep | The `ratatui` organisation, four maintainers named in `MAINTAINERS.md`, about 23.5k stars, 79.7M downloads; crossterm 251.9M downloads | Charm's; all three made a v2 this year | Ink's README lists Claude Code among its users (Ink's word; Anthropic says React and Ink only in an interview, §8). Upkeep not checked further |
| Size on the computer | Built into the one binary; no runtime [I: not measured] | One Go binary, but a second language and toolchain in the repository [I] | Node 22 or newer must be installed (`node >=22`) |
| Markdown | `tui-markdown` 0.3.13 (MIT or Apache-2.0), or Hersir's own over `pulldown-cmark` | Glamour | Not checked |
| A terminal inside a pane | `tui-term` 0.3.4 (MIT), "work in progress", on `vt100` 0.16.2 (`vt100` itself is at 0.18.1) | Not checked | Not checked |
| Images | `ratatui-image` 12.0.0 (MIT, 4 Dec 2026): kitty, sixel, iTerm2's protocol, else half blocks | Not checked | Not checked |
| Windows | crossterm is tested on conhost (Windows 10, 8.1) and Windows Terminal (Windows 10, Windows 11 arm64) | Not checked | Through Node |

All [V] on 7 Dec 2026 from crates.io, pkg.go.dev, npm and the projects' repositories (§8), except where marked.

**Why ratatui:**

- **Beside the crates.** The TUI decodes Hersir's answers with `gizai-core`'s own model types (`Task` and `Project` in
  `crates/gizai-core/src/model.rs:206`, `:77`; `ChatMessage` in `chat.rs:68`; `TerminalSession` in
  `crates/gizai-agents/src/terminal.rs:55-69`) and the
  socket code of `gizai-mcp`: it reads the very structs Hersir's answers are made from, so a renamed or removed field breaks
  its build in CI rather than its screen. Go or
  TypeScript would declare every type again. [V the types exist; I the benefit]
- **One program to ship.** A Rust binary goes next to `hersir` and `hersir-mcp` in the same release, the way
  `install.sh` and `install.ps1` already ship two. Ink needs Node 22 or newer on the computer (`npm view ink engines`:
  `node >=22`, [V]); Hersir doesn't ship Node, and only the agents' browser asks for it (`docs/features/tools.md:34`).
- **Markdown without a new parser.** `pulldown-cmark` 0.13.6 is already in the workspace (`gizai-docs`, `gizai`;
  `cargo tree -i pulldown-cmark`, [V]). Comments, descriptions and the Chief's answers render from it into ratatui text.
- **Windows.** crossterm drives the Windows console, so one TUI runs in Windows Terminal, conhost and over SSH. [V in §8]
- **Against it:** Ink would reuse the window's TypeScript (`src/types.ts`, the Markdown and mention helpers in `src/lib/`),
  and React's way of building views; Bubble Tea has the most polished widgets (Glamour, Lip Gloss). Neither outweighs
  sharing the Rust types and shipping one binary. [I]

#### The board

At 120 columns, five of the team's columns side by side; `←`/`→` show the rest. Teal `●` is an agent at work now, gold `◆`
needs you (Hersir's two status colours); everything else is plain.

```text
 Hersir · My team · GA Giz AI          ◆ 3 need you   ● 3 at work   Max: 41% session · 63% week   14:02   ? keys
┌ To do 6 · Auto ───────┐┌ In progress 3 · Auto ─┐┌ Testing 2 · Auto ─────┐┌ Review 4 ─────────────┐┌ Deploy 2 ─────────────┐
│ GA-402 Export invoic… ││● GA-399 Pushes to th… ││● GA-396 Batch the ho… ││◆ GA-398 Chats list o… ││ GA-381 Board and ch… │
│  P1 · Backend Agent   ││  Backend Agent · 14m  ││  QA Agent · 6m        ││  PR #355 · QA passed  ││  merged               │
│  Must have            ││  ▸ cargo test         ││                       ││ GA-395 Phone sign-in  ││ GA-380 Safer frames   │
│ GA-404 TUI design     ││● GA-400 Pair with a … ││◆ GA-397 TUI library   ││  PR #351 · QA passed  ││                       │
│  ⧗ Waits for GA-403   ││  Frontend Agent · 2m  ││  on hold: needs a dec…││ GA-393 …              ││                       │
│ GA-405 …              ││ GA-401 Check the PWA  ││                       ││ GA-392 …              ││                       │
│ 3 more ↓              ││                       ││                       ││                       ││                       │
└───────────────────────┘└───────────────────────┘└───────────────────────┘└───────────────────────┘└───────────────────────┘
 Needs you  ◆ GA-397 needs a decision   ◆ GA-398 review   ◆ Chief: Question "Merge GA-381?"   ◆ 2 calls wait in "Plan the PWA"
 enter open  m move  r run  s stop  c continue  / filter  t team  i inbox  : command                        ← columns 2–6 of 7 →
```

#### A card

```text
┌ GA-402 · Export invoices as CSV ──────────────────────────────── To do · Backend Agent · P1 · Must have ┐
│ [Card]  Comments 4   Activity   Runs 2   Changes 3 files   Screenshots 0                              │
├────────────────────────────────────────────────────────────────────────────────────────────────────────┤
│ Project  Kade portal (KADE)            Builds on  GA-226 Team templates · merged                       │
│ Hold     none                          Pull request  none yet                                          │
│ Labels   Must have · backend           Testing  on        Screenshots before Review  follows Kade       │
│                                                                                                        │
│ Description                                                                                            │
│   Export the month's invoices as **CSV** from the invoices page, one row per invoice.                   │
│                                                                                                        │
│ Acceptance criteria                                                              2 of 6                │
│   ☑ A CSV has one row per invoice                                                                       │
│   ☑ The header names each column                                                                        │
│   ☐ Amounts use the client's currency                                                                   │
│   ☐ …3 more                                                                                             │
└ e edit  m move  r run  C comment  h clear hold  o open PR  g go to card  y copy id  tab next tab  esc back ┘
```

#### A live run

Hersir's run events (`run_events` and the `run-events` event), not Claude Code's own screen (§3.6).

```text
┌ GA-399 · Backend Agent · run 3 (Continue) · 14m 02s of 120m · 41 of 600 tool calls · $1.84 of $10 ── ● working ┐
│ 13:48:03  Read   src-tauri/src/remote/push.rs                                                                │
│ 13:48:05  Grep   "remote_push_set" in src-tauri                                                              │
│ 13:48:11  Bash   cargo test -p gizai --test it remote_push                              ✓ 2m 10s               │
│ 13:50:20  ✗ Refused  Bash(curl https://cloud.hersir.dev/…): not in the agent's allowed commands               │
│ 13:50:31  Edit   src-tauri/src/remote/push.rs                                           +12 −3                │
│ 13:51:02  The push now goes once per device. Running the tests again…                                        │
│ 13:51:04  Bash   cargo test -p gizai --test it remote_push                              ⋯ 0m 41s               │
│                                                                                                    following ↓│
└ s stop  c continue with a note  f follow  g top  / find  i open interactively (after Stop)  esc back ───────────┘
```

#### The Inbox

```text
┌ Inbox · 5 ────────────────────────────────────────────────────────────────────────────────────────┐
│ The Chief                                                                                          │
│ ◆ Question   GA-381: merge now that CI is green?                               12:02   enter open  │
│ ◆ Approval   2 calls wait for your OK in "Plan the PWA"                         11:40   a  A  d     │
│ Run this for me                                                                                    │
│ ◆ GA-390     sudo pacman -S libayatana-appindicator                             y copy  D done, continue│
│ Cards that need you                                                                                │
│ ◆ GA-397     On hold: needs a decision. Which Rust TUI library?                  enter   h clear hold│
│ ◆ GA-398     Review · PR #355 · QA passed                                       o open PR           │
└ a approve  d discard  A approve all  enter open  esc back ─────────────────────────────────────────┘
```

#### The Chief in a pane (`hersir-tui up --tmux`, §3.6)

```text
┌ Chief · Claude Code (Max) ─────────────────────┬ Board ──────────────────────────────────────────────┐
│ > Split GA-403's plan into cards               │ (the board, narrower: 3 columns)                    │
│ ● hersir - create_task (MCP)                   │                                                     │
│   ⎿ Made GA-404 in Backlog                     │                                                     │
│ ● hersir - create_task (MCP)                   │                                                     │
│   ⎿ Waiting for your OK: GA-405 (this chat     │                                                     │
│     read a web page)                           │                                                     │
├ Inbox ◆ 1 ─────────────────────────────────────┼ GA-399 · Backend Agent ● ───────────────────────────┤
│ ◆ Approval  1 call waits in "Chief in the …"   │ (its live run)                                      │
└────────────────────────────────────────────────┴─────────────────────────────────────────────────────┘
```

The Chief's pane is Claude Code's own screen (`hersir-tui attach chief`, §5.3); the others are `hersir-tui` views.

#### How the rest works in a terminal

- **Keyboard first.** Every action has a key, shown on the key line; `?` lists them; `:` (or `Ctrl+K`) opens a palette
  of commands and items, as the window's ⌘K. `hjkl` and the arrows move; `Tab` cycles a card's tabs; `Esc` goes back.
  Keys are single letters inside a view, so they never meet tmux's prefix (`Ctrl+B`) or Zellij's mode keys. [I]
- **Mouse.** Click opens a card or a tab, the wheel scrolls; crossterm reports both. Dragging a card between columns is
  left out: `m` moves it. Text selection stays the terminal's (Shift+drag in most). [I]
- **Markdown.** Headings bold, emphasis and `code` styled, lists and task lists, quotes, code blocks with a dim
  background, tables drawn with box lines, links underlined in the accent colour and sent as OSC 8 hyperlinks where the
  terminal supports them. @ links show as the item's id and name. Images in Markdown show as their alt text. [I]
- **Diffs.** The Changes tab draws the unified diff Hersir already computes (`card_file_diff`), with `+` lines green and
  `−` lines red on the terminal's own palette, line numbers, and wrapped long lines; `o` hands the same diff to
  `$GIT_PAGER` (delta, diff-so-fancy, less) for side-by-side and syntax colours. [I]
- **Images and screenshots.** In a terminal with the kitty graphics protocol or sixel, ratatui-image draws the
  screenshot in place, scaled to the pane; elsewhere it falls back to half blocks, which show the layout at a glance but
  no text. Through tmux, images need passthrough and are fragile; over SSH every image is sent as bytes through the
  connection. So the card's Screenshots tab lists the set with captions, draws the picked one inline when the terminal
  can, and `Enter` opens the file in the system's viewer (`xdg-open`, `open`, `start`) on the computer Hersir runs on.
  What the terminals do, per ratatui-image's own table: kitty from 0.28; Ghostty through kitty's Unicode placeholders
  (Ghostty 1.4.0 claims all of kitty's published protocol); WezTerm reliably only through iTerm2's protocol; Konsole's
  sixel broken (an open bug); xterm only when started as a VT340 (`-ti 340`). Kitty's docs say its Unicode placeholders
  are what let images work inside tmux. tmux 3.4 draws sixel itself when built with `--enable-sixel`, and 3.3 added
  `allow-passthrough` (off by default; 3.4 added `all`); whether kitty images get through with passthrough alone is
  unconfirmed. [V the sources in §8, except that last point] So: inline where the terminal can, and the viewer always works.
- **Narrow terminals.** The board needs about 24 columns per column: 5 at 120, 3 at 80, 1 under 60 with the column's name
  and `←`/`→`. A card puts its properties above the description under 100 columns. The status bar drops the limits, then
  the clock, before it cuts the counts. Under 20 rows the Needs-you strip goes. [I]
- **Colour themes.** Dark by default, as Hersir; light with `--theme light` or when the terminal's background is light
  (OSC 11); the tokens' hex values in truecolor terminals, the nearest in 256 colours, and only the terminal's 16 with
  `--colors=terminal` or `NO_COLOR`, so a user's own theme (Omarchy's, say) rules. Teal and gold keep their meaning in
  all three; in 16 colours they are cyan and yellow. [I, the tokens [V] `design/tokens.json:20-27`]

### 3.6 Multiplexers and agent runners (question 6)

#### What each one is

| Tool | What it is | Licence, latest release | How another program drives it | Status of agents | Windows |
|---|---|---|---|---|---|
| **tmux** | The classic multiplexer: sessions, windows, panes, detach and attach. | ISC; 3.8 (9 Sep; the releases page shows no year, 2026 by the order of releases) | `new-window`, `split-window`, `send-keys`, `capture-pane -p`, `pipe-pane`, hooks (`pane-exited`, `alert-bell`); control mode `tmux -C`/`-CC` streams `%output` and wraps answers in `%begin`/`%end` | None of its own | No: not native. psmux (MIT, Rust, on ConPTY) is a tmux-compatible program for Windows that reads `.tmux.conf` |
| **Zellij** | A multiplexer with layouts in KDL, floating panes and WASM plugins. | MIT; 0.46.1 (24 Nov 2026) | `zellij action new-pane`, `write-chars`, `send-keys`, `dump-screen`, `list-panes`; `zellij run`; `zellij subscribe`; `zellij pipe` into plugins; layouts name a pane's command (`pane command="…"`) | 0.46 added an attention inbox fed by **OSC 7501** | Native since 0.44.0 (23 Mar 2026) |
| **WezTerm** | A terminal with its own multiplexer (local, SSH, TLS) and Lua configuration. | MIT; last stable release 3 Feb 2024, then nightlies only; "a spare time project" | `wezterm cli spawn`, `split-pane`, `send-text`, `get-text`, `list` | None | Yes (ConPTY) |
| **Herdr** (the tool Jefsev named) | "A terminal runtime for coding agents": its own multiplexer that owns the agents' terminals, a background server that keeps them alive after you detach, tmux-style prefix keys. One Rust binary. | Apache-2.0 (its LICENSE file; some write-ups say AGPL); v0.9.5 (14 Oct 2026), a preview build on 5 Dec 2026 | A socket (`~/.config/herdr/herdr.sock`, `HERDR_SOCKET_PATH`) with newline-delimited JSON: `pane.split`, `pane.send_text`, `pane.read`, `agent.prompt`, `agent.wait`, `events.subscribe` (`pane.agent_status_changed`…). The same as a CLI (`herdr pane split`, `herdr pane run w1:p2 "npm test"`, `herdr agent wait --until done`). No authentication documented. Plugins are local programs with a manifest. | idle, working, blocked, done: read from the bottom of each agent's screen against rules for Claude Code, Codex and ~20 others, or reported by the agent (`herdr pane report-agent`). `herdr integration install claude` adds a `SessionStart` hook to `~/.claude/settings.json` so a session survives a Herdr restart | Yes, "with documented limitations" |
| **Rex** (the other tool Jefsev named) | Superlogical's "magical, modern terminal", built on libghostty: sessions live on a Rex Server (local or remote) and survive disconnects; a skill lets Claude Code or Codex open tabs and panes. Opened to everyone on 3 Dec 2026, free, no account. | Licence not stated on its pages (secondary sources say proprietary: unconfirmed) | `rex run`, `rex wait`, `rex capture`, `rex send`, `rex events`, Lua through `rex do` | Working, waiting on you, done; Superlogical publishes the **Program Status Protocol (OSC 7501)**, revision 0.4 (10 Oct 2026) | The app is macOS 15+ and iOS 26+; the server runs on Linux, Windows and FreeBSD; a Windows app is alpha, a Linux app planned |
| Windows Terminal | Windows' terminal, tabs and panes. | MIT | `wt.exe new-tab`, `split-pane`, `-w 0` for the current window; it can't read a pane's output or state | None | Yes |

Sources and dates are in §8. "Rex" could be another tool: Superlogical's Rex is the only terminal or agent runner by that
name I found, and it fits Jefsev's list (open question 6).

Others in the same space, for comparison: Claude Squad (AGPL-3.0, a TUI over one tmux session and one git worktree per
agent), Agent Deck (MIT, Go, tmux, working/waiting/done detection), Vibe Kanban (Apache-2.0, a kanban web UI, now being
wound down) and Crystal (MIT, desktop, deprecated for Nimbalyst). They are pane managers; none has a board whose columns
decide who works, rules per agent, a Chief, holds or kept calls. Hersir's board is the part they don't have, so a terminal
Hersir should live *inside* such tools, not compete with their panes. [V the tools' READMEs; I the conclusion]

**OSC 7501, the one thing they share.** The Program Status Protocol is one escape sequence a program writes to its own
terminal: `ESC ] 7501 ; state=<s>:id=<path>:kind=<k>:app=<name>:title=<base64>:msg=<base64> ST`, states `idle`, `working`,
`blocked` (with `kind` `permission`, `question` or `auth`), `done`, `error`, and `clear`; at most 4,096 bytes; a program
asks `OSC 7501 ; ?` to learn whether the terminal reads it. Zellij 0.46's inbox reads it, Rex defined it, the Herdr app
reads it, and Claude Code from 2.1.295 and Codex CLI from 0.163.0 write it (Claude Code on npm is 2.1.337 today:
`npm view @anthropic-ai/claude-code version`). Whether tmux passes it through to the outer
terminal isn't documented; tmux's `allow-passthrough` with `ESC P tmux; … ESC \` is the known way. [V the spec and
Zellij's page, §8; I for tmux]

So Hersir's panes should write OSC 7501: a run's pane says `working` while the agent works, `blocked` with `kind=question`
when the card goes on hold for you, `done` when it moves on, `error` when the run fails; the Inbox pane says `blocked`
while anything waits for you. Then Zellij's inbox, Rex and the Herdr app show Hersir's state next to their own agents',
with no integration code. An interactive Claude Code Chief in a pane reports its own state already. [I: design]

#### Three setups

| | One TUI with its own panes | Hersir drives a tmux or Zellij session | Hersir plugs into Herdr |
|---|---|---|---|
| What it is | `hersir-tui` draws Chief, board, Inbox and a run side by side itself (ratatui layout) | `hersir-tui up` makes a session `hersir`: a Chief pane, a board pane, an Inbox pane, and a pane per live run that opens when the run starts and closes a minute after it ends (`tmux split-window`/`kill-pane`, `zellij action new-pane`/`close-pane`, or a Zellij KDL layout) | `hersir-tui` views run in Herdr panes; Hersir asks Herdr's socket for a pane per live run (`pane.split`, `pane.run`) and listens to `events.subscribe` |
| Needs | Nothing but a terminal (Windows Terminal, plain SSH) | tmux (Linux, macOS; psmux on Windows) or Zellij (all three) | Herdr |
| The interactive Chief pane | Needs a terminal emulator inside a ratatui widget (a VT parser such as the `vt100` crate) to show Claude Code's own screen; scrollback, selection and mouse inside it are limited. The pane can show Hersir's own chat instead, which ratatui draws natively | A real pane running `hersir attach chief` (§5.3): Claude Code's screen, the multiplexer's scrollback and copy mode | A real Herdr pane, with Herdr's status detection for Claude Code |
| Detach and come back over SSH | Only by running it inside tmux anyway | Yes (tmux detach, Zellij sessions) | Yes (Herdr's server) |
| Your own keys and layout | The TUI's | The multiplexer's, plus the TUI's inside each view | Herdr's |
| Risk | Embedding a terminal well is real work | Two integrations (tmux, Zellij) and their versions; panes per run can crowd: cap at 4, the rest as tabs | Herdr is young (0.9.x), its socket has no documented authentication, its API may change |
| Verdict | **Build first**, as separate views: `hersir-tui board`, `inbox`, `card GA-12`, `run <id>`, `chat`, `attach chief`, plus a default layout of them | **Phase 2**: `up --tmux` and `up --zellij`, which only start those same views in panes | **Later, if asked**: the views already run in Herdr panes and write OSC 7501; a Herdr plugin waits for its API to settle (open question 5) |

[I: the verdicts; the tools' facts are [V] above]

The point of building views as separate programs is that every multiplexer, Herdr and Rex can host them without code of
Hersir's own: a pane that runs `hersir-tui run GA-12` works in all of them.

#### Agents' runs: headless with a pane, or interactive in a pane

Today each run is `claude -p --output-format stream-json --verbose --permission-mode … --strict-mcp-config …`
(`crates/gizai-agents/src/claude.rs:72-121`), started by Hersir in a process tree of its own (`os::spawn_tree_tokio`),
its stream parsed line by line (`process.rs`, `stream.rs`). [V]

| | Headless as now, output shown in a pane | Interactive Claude Code in a pane (`claude --resume <id>` style) |
|---|---|---|
| **The GIZAI_RESULT line** | Read from the run's last message; a run that ends without it gets one nudge, then holds the card "stalled" (`runs.rs:2176`, `docs/features/board.md:115-121`). [V] | An interactive session doesn't end after its answer: it waits for input. Hersir would need a `Stop` hook to learn that a turn ended, read the last message from the transcript, and then end the session itself or leave it to you. Anyone typing into the pane changes the run's task midway, and the result is whatever the last answer says. The nudge becomes typing. [I] |
| **Permissions** | Headless: nobody can approve, so a call outside the allowed list is refused and the run goes on ("How this run works", `docs/features/tools.md:76`). [V] | Interactive Claude Code asks the person at the pane. Unwatched, the run stands still at the prompt until its time limit. To keep "refused, not asked", Hersir must start it with prompts off (`--permission-prompts none`, which chat turns use, `claude.rs:91-93`), and then it is a headless run drawn in a pane. [V the flag; I the rest] |
| **Limits** | Time, tool calls and spending, counted from the stream; `--max-budget-usd`; Stop ends the tree (`claude.rs:110`, `runs.rs`). [V] | Time: Hersir can still end the tree. Tool calls: need a `PreToolUse` hook that counts and refuses. Spending: from the transcript's usage, after the fact. [I] |
| **Refused calls** | Listed per run from the stream's `permission_denials` ("Refused in this run", `docs/features/tools.md:116-124`). [V] | Not in a stream; a `PermissionDenied` hook could tell Hersir of each one (the event exists, code.claude.com/docs/en/hooks [V]), else they are read back from the transcript. [I] |
| **Memory and CPU caps, environment** | The run starts in Hersir's slice (Linux) or Job Object (Windows), at low priority, with an environment that holds no other program's keys (`docs/features/cli.md:27-33`, `board.md:58-62`). [V] | A pane's program is the multiplexer's child, not Hersir's: it gets the multiplexer server's environment (with every key in it) and no cap, unless Hersir wraps the command (`env -i …`, `systemd-run --user --scope`), which tmux and Zellij can't check. [I] |
| **Codex, Gemini, other CLIs** | All the same way (stream or text). [V] | Each CLI's own interactive screen and rules. [I] |
| **What you see** | The run's events as Hersir parses them: tool lines, text, refusals, limits, pushes. Not Claude Code's own screen. | Claude Code's own screen, and you can step in. |

**Recommendation: keep runs headless.** Everything that makes a card trustworthy (the result line, refusals, limits, caps,
clean environment, nudge, push after the run) rests on the stream and on Hersir owning the process. A pane per live run
shows its events (`hersir-tui run <id>`). To step in, **Stop** the run and press `i` (open interactively): a new pane
runs `cd <worktree> && claude --resume <session id>`, the command the Run panel copies today (`src/lib/runs.ts:30`); Claude
Code resumes a `-p` session by its id (code.claude.com/docs/en/sessions, §8). What you do there is yours, as a card you work
on yourself is; **Continue** afterwards hands it back to the agent in the same session. [V the parts; I the flow]

### 3.7 Platforms (question 7)

| | Linux | macOS | Windows |
|---|---|---|---|
| `hersir-tui` (ratatui on crossterm) | Yes | Yes | Yes: crossterm drives the Windows console (Windows Terminal, conhost) |
| Reaching Hersir | The user-only socket in `$XDG_RUNTIME_DIR/gizai/` (`mcp.rs:37-72`) | `<data>/mcp.sock` (no `XDG_RUNTIME_DIR`) | The named pipe `\\.\pipe\gizai-<user>-<data>`, kept to the user by its DACL; the client checks the server's user (`mcp.rs:45-52`, `crates/gizai-mcp/src/bin/gizai-mcp.rs:130-159`) |
| Over SSH into the computer | Yes, as the same user: the socket is there in the SSH session too (with `pam_systemd`, the same `XDG_RUNTIME_DIR`) [I]. A session without `XDG_RUNTIME_DIR` would compute `<data>/mcp.sock` instead (`mcp.rs:40-43`, `:59-72`) and miss the desktop's socket, so the TUI also tries `/run/user/<uid>/gizai/<key>.sock` [V the code; I the fix] | Yes [I] | Through OpenSSH for Windows the pipe is reachable as the same user [I]; the pipe refuses clients on other computers (`reject_remote_clients`, `mcp.rs:166`), but a program in an SSH session runs on the PC itself, so it counts as local |
| Multiplexer | tmux, Zellij | tmux, Zellij | Zellij (native since 0.44), psmux; Windows Terminal's `wt.exe` can open panes but not read them |
| The Chief's interactive Claude Code | In a Hersir terminal (portable-pty) | The same | ConPTY, as Hersir's terminals already use (`docs/PLATFORMS.md:51`); Claude Code on Windows needs Git Bash, which Settings → Coding CLIs already checks (`docs/PLATFORMS.md:70`) |
| Inline images | kitty, Ghostty, foot (sixel), WezTerm (iTerm2's protocol); Konsole's kitty support is experimental and its sixel is broken | kitty, Ghostty, WezTerm, iTerm2 | Windows Terminal and conhost: sixel since Preview 1.22.2362.0 (its page shows 27 Aug without a year; when it reached the stable channel is unconfirmed); else the system's viewer |
| `hersir-tui serve` (phase 3) | A systemd user unit | A launchd agent | A Scheduled Task at logon, or just a console window; not a Windows service (services run as another user, without your keychain or CLIs) [I] |

Hersir runs the Windows-native CLIs, never inside WSL (`docs/PLATFORMS.md:7`). A TUI inside WSL can't reach a Windows
Hersir's named pipe through the user's socket rules [I], so on Windows the TUI is the Windows build, in Windows Terminal
or Zellij.

### 3.8 Safety (question 8)

The terminal app keeps the desktop app's rules. Rule by rule:

- **The socket and its key.** The client API is on the same user-only socket: 0600 in a 0700 folder of yours, same-user
  checks with `SO_PEERCRED` and `LOCAL_PEEREPID`, the named pipe's DACL (`mcp.rs:1-14`, `:86-122`, `:188-212`). [V] The TUI
  gets a key of its own: a lasting token with the scope `{"client": "terminal"}`, minted by **Connect** in Settings (or a
  first `hersir-tui` run that the desktop app confirms with a question, like a Remote pairing), kept in the OS keychain
  (never in a file, never in an environment variable), with only its fingerprint in the database, as Claude Desktop's
  (`claude_desktop.rs:1-6`). Disconnect revokes it; a revoked key ends an open connection at its next message, as
  `serve_while` does for Claude Desktop (`crates/gizai-mcp/src/lib.rs:295-326`). [I: design on [V] parts]
- **Why a key at all, when the socket checks the user?** Every program of yours is the same user, agents' `npm test`
  included (`docs/features/tools.md:64-68`). Without a key, an agent's script could open the socket and approve its own
  kept calls. The key doesn't remove that risk (a script can read the keychain too, on Linux without asking), it narrows
  it to a secret that has to be stolen, as for Claude Desktop's key and Remote's device keys. [V the docs; I the weighing]
- **Secrets in the keychain.** The TUI never sees MCP secrets, tokens or the Bitbucket login: Settings fields that hold
  them only send them into the keychain, as the window does. [V `cli.md:24-26`]
- **A run's environment holds no other programs' keys.** Unchanged: runs stay Hersir's (§3.6). The TUI's key lives in the
  keychain, so even a `HERSIR_TOKEN`-style variable would be stripped from runs (`*_TOKEN`, `cli.md:27`). The Chief's
  Claude Code gets its key only in its MCP config, deleted once read, and bound to its tree. [V the rules; I the design]
- **The Chief's trust rules.** Marked chats: kept for the Chief's Claude Code by reading its transcript (§3.4); until that
  spike passes, the rough form's rule holds: Claude Code's own permission prompt is the check, and the TUI says so above
  the Chief pane, as `docs/features/claude-desktop.md:51` does. Holds only you clear: the TUI is you (its key's actor is
  `you_id`), so Clear hold, OK, Approve and Discard work in it, as on a full Remote device (`docs/remote.md:154-163`). The
  Claude Code Chief's key is the Chief's rules, so it can't. [V the rules; I the design]
- **What the TUI must not do that the window does.** Nothing extra: it calls the same commands with the same checks, from
  the same allowlist (§5.2), and `remote_log`-style "Last actions" lists what it did. [I]
- **Copy and paste.** A terminal pastes text as keystrokes. The TUI turns on bracketed paste, so a pasted command lands in
  an input box and never runs a key binding. [I]

### 3.9 Verdict and size (question 9)

**Verdict: feasible.** Nothing core needs to be dropped. The engine already doesn't depend on Tauri; Remote already
proved that another client can call the window's commands with every rule in force and follow its events; the socket,
the token scopes and the terminal sessions exist. What is new is a client API on the local socket, the TUI itself, a
Hersir-started Claude Code Chief, and later a headless engine. [I, on the [V] findings of §3.3]

**The phased plan** (cards in §6; sizes in agent time, against this project's median Done card of 44 agent minutes and
90th percentile of 115; each build card also gets a QA run of roughly 30 to 45 minutes, more when QA sends it back):

| Phase | What you get | Cards | Rough size |
|---|---|---|---|
| **1. The Chief on Claude Code CLI, and a read-only board** | `hersir-tui`: the board, a card, live runs and the Inbox, following Hersir's events; the Chief as interactive Claude Code in a pane, started by Hersir with a key of its own; Settings → Terminal app (Connect, Disconnect); OSC 7501 status for Zellij, Rex and Herdr. Needs the desktop app running (also over SSH into that computer). | 4 (design, client API, views, Chief) | about 6 h of building + 2 h of QA |
| **2. Acting on cards and runs** | Move, comment, Run, Stop, Continue, holds, approvals and Run this for me from the TUI; cards made and edited (`$EDITOR`); Hersir's own chat in a pane (threads, queue, pins, kept calls); Changes and screenshots; `hersir-tui up --tmux` and `--zellij`, a pane per live run, Open in terminal, open interactively. | 3 | about 5 h + 2 h |
| **3. Headless, and the rest** | The engine in a crate of its own; `hersir-tui serve` runs Hersir with no desktop (a server, a VM, SSH), with the same API; Settings, agents, teams and columns, clients and projects, Memory, Usage and files in the TUI. | 4 | about 7 h + 3 h |

Altogether about 11 cards and **roughly 25 agent hours** (20 to 30 with rounds back from QA). Phases 1 and 2 have cards
that can run at the same time (§6). [I: estimates from the sizes of comparable cards here]

**What the desktop app must change:** a client protocol on its socket next to MCP (§5.2); Remote's allowlist and events
usable by a local caller; a Terminal app section in Settings → MCP servers; a "Chief in the terminal" command, whose
thread shows in its Chat list too; in phase 3, its engine moves into a crate both programs link. The window's screens
don't change.

**How the two stay in step, one source of truth:**

- **One set of commands.** The TUI calls the window's own commands, by the same names and arguments (`src/api.ts`),
  through the same allowlist; no rule is written twice. A new command fails a test until it is put on a list: the
  test that already lists every `#[tauri::command]` against `ALLOWED` and `HOST_ONLY`
  (`src-tauri/tests/it/remote_dispatch_test.rs:122`) gets the terminal's list too. [V the test]
- **One set of events.** The TUI follows the window's event names and payloads (`events.rs:29-30`). [V]
- **One release.** `hersir-tui` ships next to `hersir` and `hersir-mcp` from the same tag; its hello says its version and
  Hersir answers with the oldest TUI it serves, as Remote's `min_device` does (`docs/remote.md:72-78`). [I]
- **One definition of done.** A card that adds a feature says its terminal form, or "desktop only, because …", and its
  `docs/features/*.md` page gets an "In the terminal" line. This is a Team Lead rule, not code. [I]

---

## 4. Options (question 3)

Facts every option meets [V]:

- **One Hersir per data folder.** `<data>/gizai.lock` is held with an exclusive lock while Hersir runs; a second one stops
  ("Hersir is already running with the data in …", `src-tauri/src/lib.rs:268-278`), because it "would treat the first
  one's running agents as left behind and stop them, and take over its chat socket". At start Hersir ends what it finds
  of runs that were live (`lib.rs:415-426`). On Linux a second start brings the first window forward (`lib.rs:696-702`).
- **SQLite in WAL mode** with one writer connection behind a mutex and a few readers, all in one process
  (`crates/gizai-core/src/db.rs:1-50`, `:242`). Live runs, chat turns, the queue's state and the board check's timer live in
  that process's memory (`runs::RunManager`, `chat::ChatManager`).
- **Agents are that process's children**, in its process group, slice or Job Object, so Stop and quitting reach them.
- **Events are callbacks in that process** (`AppState::notify`, `lib.rs:498-515`), and only Remote carries them elsewhere.

### Option A: a headless Hersir; the desktop app and the TUI are two clients of one API

The engine and its loops move out of `src-tauri` into a service (say `hersird`) that owns the data folder, the database,
the runs, the chats and the board checks. The desktop app becomes a client: every `invoke` of its window goes over the
socket to the service, and the service's events come back.

- **What it takes:** (1) the engine into a crate with no Tauri (§3.3: 44 files already don't import it; `AppState`,
  `open_data` and the loops move with them; desktop notifications behind a small trait); (2) each command's body into an
  engine function, so the service can run it without an `AppHandle`; (3) the service program: lock, loops, socket, the
  client API; (4) in the desktop app, a forwarder for all 266 commands and 14 events, including the terminals' byte streams
  (Tauri `Channel`s today, `src-tauri/src/terminal.rs:75`) and the files it opens; (5) a lifecycle: who starts the service
  (the app, a systemd unit, launchd), what closing the window and "Quit Hersir completely" mean now, and an update that
  replaces two programs that must match.
- **Libraries:** none new; tokio and the socket code Hersir has.
- **Over SSH or on a server, no desktop:** yes.
- **Desktop app and TUI on one data folder at once:** yes: the service owns it, both are clients.
- **Live updates:** events pushed over the socket.
- **Risks:** high. Every one of the window's calls changes path; a service and an app of two versions; a service that
  crashes under a window that still looks fine; Windows' services run as another user, without your keychain and CLIs, so it
  would be a logon task. Nothing reaches the terminal before steps (1) to (4) are done.
- **Size:** 8 to 12 cards before a TUI shows a board. [I]

### Option B: the TUI as a client of the running desktop app, over what exists

Two doors exist today:

- **B1, the MCP socket** (`hersir-mcp`'s, with a Claude Desktop-style key). It offers the Chief's 49 tools: answers
  written for a model, no events (Claude Desktop's board view asks `board_changes` again and again, GA-344, `tools/mod.rs:155-170`),
  no run output, and by design no tool that approves a kept call or clears a "waits for your OK" hold. A read-only board
  that polls would work today; a TUI that acts and streams would not.
- **B2, Remote's allowlist and events** (`dispatch.rs`, `events.rs`): exactly the window's commands, with every rule, and
  the 8 events, batched every 250 ms. But they reach only a paired device, through Hersir Cloud's relay (Noise over
  Reverb, `docs/remote.md`), so a TUI on the same computer would need the Personal plan and the internet to talk to the
  Hersir next to it. (It would also let a TUI on another computer use this one: worth keeping in mind, not a first step.)

- **What it takes:** B1: no backend change, a TUI that polls. B2: a TUI that pairs and speaks Noise (the Rust code is in
  `crates/gizai-cloud-client`), and Remote turned on.
- **Over SSH, no desktop:** only where the desktop app runs (SSH into that computer works: §3.7). Not on a server.
- **On one data folder:** yes, the TUI is a client.
- **Live updates:** B1 by polling (`board_changes`); B2 by events, through the cloud.
- **Risks:** B1 can't do half of the inventory; B2 makes local use depend on Hersir Cloud.
- **Size:** B1 small but incomplete; B2 3 to 4 cards of TUI and pairing.

### Option C: a TUI that links the crates in its own process

`hersir-tui` opens the database with `gizai-core` and starts runs with `gizai-agents`, as Hersir does.

- **What it duplicates:** the whole engine, because it isn't in the crates: the run loop, the chat, the board check, the
  tools, kept calls, PR checks (`runs.rs`, `chat.rs`, `board.rs`, `tools/`, `pending.rs`, `pulls.rs`, `ask_lead.rs`: 10,766
  lines; 19,361 with every other `src-tauri` file that doesn't import Tauri). Linking `gizai_lib` instead pulls in Tauri and, on Linux, WebKitGTK and GTK (`src-tauri/Cargo.toml:27`,
  `:63-65`): a terminal program that needs a desktop's libraries installed.
- **Over SSH, no desktop:** yes, when it owns the data folder.
- **On one data folder with the desktop app:** no. The lock refuses it, and rightly: two engines would each think the
  other's runs were left behind, both would start agents from Auto columns and both would check the board. A read-only C
  (the database opened read-only, which WAL allows) could show the board beside the desktop app, and nothing else.
- **Live updates:** inside its own process, yes; from the desktop app's process, only by polling (`PRAGMA data_version`
  or the change feed, `crates/gizai-core/src/feed.rs`).
- **Risks:** two programs that can each own the data and drift apart; every rule written twice or the engine moved anyway.
- **Size:** it ends up as A's engine move without A's single owner.

### Option D (recommended): one client API, served first by the desktop app, then also by a headless Hersir

Take B2's doorway (the allowlist and the events) and serve it **locally, on the socket `hersir-mcp` already dials**, to a
`hersir-tui` with a key of its own (§5.2). In phase 1 the desktop app serves it: its engine stays in-process, the window
changes nothing. In phase 3 the engine moves into a crate (A's step 1 and 2, nothing more), and `hersir-tui serve` runs it
with no desktop and serves **the same API**, so the TUI doesn't change. Whichever program owns the data folder serves the
API; the other one is a client or says why it can't start.

- **What it takes:** phase 1: a client protocol beside MCP on the socket (the hello line says which), Remote's `check`
  and `run` and its event queues for a local caller, a key, and the TUI. Phase 3: the engine crate and `serve`.
- **Libraries:** ratatui and crossterm for the TUI (§3.5); nothing new in Hersir.
- **Over SSH, no desktop:** phase 1 over SSH into a computer where the desktop app runs; phase 3 anywhere.
- **On one data folder:** yes: one owner (the desktop app or `serve`), any number of TUIs.
- **Live updates:** events, Remote's 8, with its 250 ms batches (`events.rs:32-33`); the Chief's pane is a terminal stream.
- **Risks:** the allowlist leaves out what a local TUI needs and a device mustn't have (terminals, some Settings): a second
  list for the local client fixes that (§5.2); the engine move in phase 3 is large but mechanical, and the test suite
  (52k lines in `src-tauri/tests`) guards it.
- **Size:** 11 cards over three phases (§3.9), with something useful after the first four.

### Comparison

| | A: headless service, two clients | B: client of the desktop app as it is | C: crates in-process | **D: one API, desktop first, headless later** |
|---|---|---|---|---|
| Effort before a first board in the terminal | 8 to 12 cards | B1: 1 card (polling, read-only); B2: 3 to 4 | 6+ (the engine moved anyway) | **3 cards** |
| Effort for everything | 12 to 15 | can't reach it (B1), or cloud-bound (B2) | duplicates or moves the engine | **11** |
| Risk | high: every call of the window changes path | low (B1), medium (B2) | high: two owners | **low in phase 1, medium in phase 3** |
| Over SSH, no desktop | yes | no (yes into a computer running it) | yes, alone | **phase 3: yes; phase 1: into a computer running it** |
| Beside the desktop app on one data folder | yes | yes | no (read-only at best) | **yes** |
| Live updates | events | B1 polling, B2 events through the cloud | polling across processes | **events** |
| Desktop app changes | becomes a client | none | none | **small, then the engine crate** |

**Recommendation: D.** It gives Jefsev the Chief on Claude Code CLI and a live board in the terminal after four cards,
keeps the desktop app as it is, reuses the one part of Hersir already built for "another client runs my commands with
every rule" (Remote's allowlist and events), and reaches A's headless Hersir later without making the desktop app a
client of a service. If running Hersir on a server with no desktop turns out to matter most, phase 3 can move first;
nothing in phases 1 and 2 is lost. [I]

---

## 5. The design of option D

### 5.1 The screens

The sketches are in §3.5. How they fit Hersir's design system (`design/README.md`, `design/tokens.json`):

- **Colours.** Hersir's rules carry over: teal `--live` only for an agent working now (`●`), gold `--needs` only for
  "needs you" (`◆`), blue accent for focus and links, dark first. The TUI reads `design/tokens.json` at build time (a
  `build.rs` that writes Rust constants), so a token changed for the window changes the TUI too. In a truecolor terminal
  (`COLORTERM=truecolor`) it uses the tokens' hex values; in a 256-colour one the nearest; with `--colors=terminal` (or
  `NO_COLOR`) only the terminal's 16 colours and bold, so a user's terminal theme rules. Light theme by `--theme light`, or
  from the terminal's background when it answers the OSC 11 query. [I]
- **Type.** The terminal's font. Hersir's fonts (Atkinson Hyperlegible Next and Mono) are a recommendation in the docs, not
  something the TUI can set.
- **Layout.** A status bar on top (team, project, "◆ 2 need you", "● 3 at work", the Claude Code accounts' limits, the
  time), the view, and a key line at the bottom, as Hersir's top bar and the Changes view's keys (n, p, Esc) do. Widths:
  from 120 columns the board shows 5 columns of 22; from 80, 3 columns with `←`/`→` to scroll the rest; under 60, one column at
  a time with its name in the header. Height under 20 rows drops the Needs-you strip.
- **Words.** The window's texts, word for word, where the TUI shows the same thing (holds, refusals, the questions before
  Archive all or a removal): they come from Hersir's answers, not from the TUI.

### 5.2 The data, the commands and the API

No new tables in phase 1 but a token scope; the terminal's Chief thread is a chat thread with a kind of its own.

**The client API, `hersir-client/1`** (contract C1, word for word in §6):

- **Where:** the socket of `mcp::socket_path` (`src-tauri/src/mcp.rs:37-72`), moved to `gizai_mcp::socket_path` so
  `hersir-tui` finds it the same way.
- **Hello:** `{"token": "<key>", "protocol": "hersir-client/1", "app": "hersir-tui 0.23.0"}`. A hello without `protocol`
  is MCP, as today (`crates/gizai-mcp/src/lib.rs:333-337` reads only `token`), so `hersir-mcp` and Claude Desktop are
  untouched. Hersir answers `{"ok": true, "protocol": "hersir-client/1", "app": "hersir 0.23.0", "host": "<computer
  name>", "you_id": "<id>", "min_client": "0.23.0"}`, or `{"error": "<why>"}` and closes. Only a key whose scope is
  `{"client": "terminal"}` may speak it.
- **Then JSON-RPC 2.0, one message per line, both ways**, any number of calls in flight:
  - `call`: `{"jsonrpc": "2.0", "id": 7, "method": "call", "params": {"cmd": "list_tasks", "args": {"filter": {}}}}`, with
    the command's arguments in camelCase as `invoke` sends them (as Remote's `call`, `docs/remote.md:169-176`). Answer:
    `{"jsonrpc": "2.0", "id": 7, "result": <the command's value>}`, or `{"jsonrpc": "2.0", "id": 7, "error": {"code":
    -32000, "message": "<the sentence>", "data": {"kind": "unknown" | "host_only" | "refused" | "failed"}}}`.
  - `watch`: `{"method": "watch", "params": {"events": ["rows-changed", "runs-changed", "run-events", "chat-changed",
    "chat-events", "update-changed"]}}`; answer `{"events": [...]}`. Then Hersir sends notifications `{"jsonrpc": "2.0",
    "method": "event", "params": {"name": "<event>", "payload": <the window's payload>}}`, batched and ordered as for a
    Remote device (`events.rs:1-16`).
  - Files out (`open_file`, `screenshot_bytes`): the answer is `{"path": "<the file in the data folder>", "mime": "…"}`:
    the TUI runs as you on the same computer, so it reads the file; nothing is copied.
  - Terminals (the Chief's pane): `attach` `{"terminal": "<id>"}` starts notifications `{"method": "terminal-output",
    "params": {"terminal": "<id>", "data": "<base64>", "seq": n}}`; `terminal_input`, `terminal_resize` and `terminal_ack`
    are calls with the window's arguments (`docs/research/terminal.md` contract CT), so a flood can't outrun the client.
- **What a terminal client may call:** Remote's `ALLOWED` (`dispatch.rs:242-401`) plus a list `LOCAL` of what only a
  client on the same computer may do: in phase 1 the `terminal_*` commands and `chief_terminal_open`; in phase 3 the
  Settings and agent commands Remote keeps on `HOST_ONLY` (`dispatch.rs:405-445`), because the TUI *is* on the host.
  Writes go into `remote_log` under the caller "Terminal" (`docs/remote.md:201-203`), so Settings shows its Last actions.
- **The key:** Settings → MCP servers → **Terminal app**: Connect, Connect again, Disconnect, Connected since, Last actions,
  as Claude Desktop's section (`docs/features/claude-desktop.md:7-36`). Connect mints `tokens::mint_lasting(you,
  {"client": "terminal"})` (`crates/gizai-core/src/tokens.rs:57`) and puts the key in the keychain
  (`gizai_agents::secrets::Keychain`, `crates/gizai-agents/src/secrets.rs:23`, service "Hersir", account `terminal:<data folder key>`);
  `hersir-tui` reads it there. No key: `hersir-tui` says "Connect the terminal app first: in Hersir, Settings → MCP servers →
  Terminal app → Connect."

**New commands** (phase 1):

- `chief_terminal_open(cli: Option<String>) -> ChiefTerminal { terminal: TerminalSession, thread_id: String, session_id: String }`:
  starts the Chief's interactive Claude Code in a Hersir terminal (§3.4), or answers the one that runs.
- `terminal_client_status() -> TerminalClientStatus { connected_at: Option<i64> }`, `terminal_client_connect()`,
  `terminal_client_disconnect()`: the Settings section.

**Files that change** (by phase):

| Phase | File | Change |
|---|---|---|
| 1 | `crates/gizai-mcp/src/lib.rs` | `socket_path` moves here; the hello's `protocol` |
| 1 | `src-tauri/src/mcp.rs` | `serve_turn` hands a `hersir-client/1` hello to the client server |
| 1 | `src-tauri/src/client.rs` (new) | The client API: calls through `dispatch::check` and `run`, `watch`, `attach` |
| 1 | `src-tauri/src/remote/dispatch.rs`, `events.rs` | `LOCAL`; a local caller; queues for a local watcher |
| 1 | `src-tauri/src/terminal_client.rs` (new), `commands.rs`, `lib.rs` | The key and its three commands |
| 1 | `src-tauri/src/chief_terminal.rs` (new), `chat.rs` | The Chief's Claude Code: start, key, MCP config, transcript, marks, usage |
| 1 | `src/components/settings/…`, `src/api.ts` | The Terminal app section |
| 1 | `crates/hersir-tui/` (new), `Cargo.toml` | The TUI (ratatui, crossterm) |
| 1 | `install.sh`, `install.ps1`, `packaging/`, `.github/workflows/` | Ship `hersir-tui` next to `hersir-mcp` |
| 1 | `docs/features/terminal-app.md` (new), `docs/settings.md` | The user's docs |
| 3 | `crates/hersir-engine/` (new), most of `src-tauri/src/` | The engine moves; `src-tauri` keeps the commands' wrappers, the window, tray and notifications |
| 3 | `crates/hersir-tui/src/serve.rs` (new) | `hersir-tui serve` |

### 5.3 The Chief's pane

`hersir-tui attach chief` (and `attach <terminal id>`) is a plain relay, like `dtach`: it puts your terminal in raw mode,
sends what you type with `terminal_input`, writes the terminal's bytes to your screen as they come, and sends your size on
each resize (`SIGWINCH`; on Windows the console's resize events). It draws nothing itself, so Claude Code's own screen,
colours and OSC 7501 reach your multiplexer as they are. Detach with a key (`Ctrl+\` twice) leaves the Chief running in
Hersir; the desktop app's Terminal page can show the same terminal, one place at a time, as Hersir's terminals already
work (`docs/research/terminal.md` §1). In the TUI's own layout (no multiplexer), the Chief's pane shows Hersir's own chat
by default; showing Claude Code's screen inside a ratatui pane needs a terminal emulator widget (§3.5) and comes in phase 2
if wanted. [I]

### 5.4 Security and privacy

§3.8 has each rule. In short: same user-only socket, a key of its own in the keychain, the window's commands and rules
only, a log of what the TUI changed, the Chief's Claude Code on a key bound to its process tree, runs untouched. The TUI
sends nothing anywhere but to Hersir's socket, and keeps nothing on disk but its own settings (keys, theme) in
`~/.config/hersir/tui.toml` (`%APPDATA%\Hersir\tui.toml`). [I]

### 5.5 How it is tested

- **The client API** (Rust, `src-tauri/tests/it/`): a test Hersir (`test_state`) serving its socket in a temp folder; a
  refused hello (no key, a Claude Desktop key, a revoked one), a call on `ALLOWED`, one on `HOST_ONLY` refused with its
  kind, one on `LOCAL`, `watch` with a run's events in order and batched, a key revoked while connected, the Windows pipe
  behind `cfg(windows)`. The existing test that every command is on a list gains `LOCAL`.
- **The TUI** (`crates/hersir-tui/tests/`): each view drawn on ratatui's `TestBackend` and compared as text (the sketches
  in §3.5 become the expected screens), keys driving state, narrow widths, no colours. Against a test Hersir with the fake
  Claude Code (`crates/gizai-agents/tests/fake-claude*`), never the real one.
- **The Chief's terminal:** a fake `claude` that writes a transcript with a tool from outside Hersir and then calls a
  Hersir tool through the shim; the call must be kept for Approve. The spike's first test.
- **Multiplexers:** the command lines `up --tmux` and `--zellij` build, as text; on Linux CI a detached tmux on its own
  socket (`tmux -L hersir-test`), never the user's server.
- **The window's section:** `npm test` and `scripts/ui-test.sh` (cage), as every Settings change.

### 5.6 What is left out

The PWA (unchanged; it already shares the allowlist), other AI apps as clients (GA-347), a Herdr plugin, running runs as
interactive sessions, images over SSH, the TUI as a Remote device of another computer, a Windows service, the Memory
graph, the Docs page itself, the Editor itself, and drag and drop.

---

## 6. Proposed cards

Eleven cards in three phases. One feature, the terminal app, but a big one: each card is one pull request that fits one
agent run. The TUI is Rust: the agent that builds a TUI card needs `cargo` in its allowed commands (open question 7).

| # | Card | Role | Starts in | Builds on | Can run beside |
|---|---|---|---|---|---|
| **Phase 1** |
| T1 | Design: Hersir in the terminal: views, keys and colours | design | Design | — | T2 |
| T2 | The terminal app's API on Hersir's socket, its key, and `hersir-tui status` | backend | To do | — | T1 |
| T3 | `hersir-tui`: the board, a card, live runs and the Inbox (read-only) | frontend | To do | T1, T2 | T4 |
| T4 | The Chief on Claude Code CLI, started by Hersir | backend | To do | T2 | T3 |
| **Phase 2** |
| T5 | `hersir-tui` acts: cards, runs, holds and approvals | frontend | To do | T3 | T6, T8 |
| T6 | `hersir-tui`: Hersir's own chat with the Chief | frontend | To do | T3 | T5, T8 |
| T7 | `hersir-tui` in tmux and Zellij; Changes and screenshots | frontend | To do | T5, T4 | T6, T8 |
| **Phase 3** |
| T8 | The engine in a crate of its own, part 1: state, start and loops | backend | To do | T4 | T5, T6, T7 |
| T9 | The engine, part 2: the commands' bodies as engine functions | backend | To do | T8 | T7 |
| T10 | `hersir-tui serve`: Hersir with no desktop | backend | To do | T9 | — |
| T11 | `hersir-tui`: Settings, agents, teams, clients and projects, Memory, Usage, files | frontend | To do | T5, T10 | — |

### Phase 1: the Chief on Claude Code CLI, and a read-only board

**T1. Design: Hersir in the terminal: views, keys and colours** (design, Design)
Writes `design/terminal.md`: the board, a card, a live run, the Inbox, the Chief's pane and the status bar as text
screens at 160, 120, 80 and 60 columns, from the sketches in `docs/research/terminal-app.md` §3.5; one key table; the
tokens' colours in truecolor, 256 and the terminal's 16; the empty, loading, offline and error states.
- [ ] Each view at the four widths, with its empty state ("Nothing needs you."), "Hersir isn't running" and a refusal shown
- [ ] One key table for all views; no key a view uses clashes with tmux's prefix (Ctrl+B), Zellij's default modes or Claude Code's own keys, in the Chief's pane
- [ ] Teal only for an agent at work, gold only for needs you, blue for focus and links; each colour named by its token
- [ ] Every text is the window's where the window says the same thing (named with its file)
- [ ] Mouse: what a click and the wheel do in each view

**T2. The terminal app's API on Hersir's socket, its key, and `hersir-tui status`** (backend, To do)
Contract C1 below. The client protocol beside MCP on the socket; calls through Remote's allowlist plus `LOCAL`; `watch`
with Remote's event queues; Settings → MCP servers → Terminal app; a crate `crates/hersir-tui` with `hersir-tui status`.
- [ ] A hello with `"protocol": "hersir-client/1"` and a terminal key gets the welcome line; a hello without `protocol` is MCP as before (the `hersir-mcp` and Claude Desktop tests pass unchanged)
- [ ] A Claude Desktop key, a chat turn's token, a revoked or unknown key: `{"error": …}` and the connection closes
- [ ] `call` runs each command on `ALLOWED` and `LOCAL` with the window's arguments and rules; one on `HOST_ONLY` answers kind `host_only`, an unknown one `unknown`
- [ ] `watch` delivers the window's payloads; `run-events` and `chat-events` at most once every 250 ms per run or chat, in order, a change never before the events that came first (GA-396)
- [ ] Settings → MCP servers → Terminal app: Connect, Connect again, Disconnect, Connected since, Last actions; Disconnect ends an open connection at its next message
- [ ] The key is in the keychain; the database keeps only its fingerprint; it never shows in a log
- [ ] `hersir-tui status` prints "Connected to Hersir 0.23.0 on PC as Jeffrey", or why not ("Hersir isn't running", "Connect the terminal app first: …"), with exit codes 0 and 1
- [ ] Over SSH without `XDG_RUNTIME_DIR` (Linux), `hersir-tui` still finds the desktop app's socket in `/run/user/<uid>/gizai/`
- [ ] The test that puts every `#[tauri::command]` on a list knows `LOCAL`; CI green on Linux, macOS and Windows

**T3. `hersir-tui`: the board, a card, live runs and the Inbox (read-only)** (frontend, To do; builds on T1, T2)
The views of T1 on ratatui and crossterm, following Hersir's events: `hersir-tui` (a default layout), `hersir-tui board`,
`card <id>`, `run <id>`, `inbox`; the status bar with the Claude Code accounts' limits; OSC 7501 from `run` and `inbox`.
Nothing changes Hersir yet; a key that would says "Comes in a later version".
- [ ] The board: columns side by side with Auto or Manual, cards with id, title, priority, labels, assignee, `● working` and `◆` needs you, "Waits for GA-226"; team and project filters; `/` search
- [ ] A card: properties, description and criteria as Markdown, comments, activity, runs, pull request and QA's verdict
- [ ] A live run: its events as they come (tool lines, text, refusals, pushes), its limits in the header, follow and scroll
- [ ] The Inbox: the window's three groups in its order, with counts; the status bar's count matches the window's
- [ ] Each view updates from events within a second of the window, with no polling; "Hersir isn't running" and back again when it returns
- [ ] `run` writes OSC 7501 `working`, `blocked` (`kind=question`), `done` and `error`; `inbox` writes `blocked` while anything waits
- [ ] Views drawn on `TestBackend` at 120, 80 and 60 columns match T1's screens; `NO_COLOR` and 16-colour modes
- [ ] Runs on Linux, macOS and Windows (Windows Terminal)

**T4. The Chief on Claude Code CLI, started by Hersir** (backend, To do; builds on T2)
Contract C2 below. Hersir starts interactive Claude Code as the Chief in one of its terminals (§3.4), with a key bound to
that terminal's process tree; reads the session's transcript for marks, kept calls and usage; `hersir-tui attach`.
Starts with the spike: a fake `claude` that writes its transcript, and the real Claude Code's transcript format checked
by hand on Jefsev's computer (a `run_for_me` line), before the rest is built on it.
- [ ] `chief_terminal_open` starts it on the account picked, in `<data>/lead`, with the Chief's brief, its MCP servers and Hersir's as `hersir`, the code copies as `--add-dir`; a second call answers the one that runs
- [ ] The MCP config file is gone once Claude Code's servers started; the key works only for processes in that terminal's tree, and ends with it
- [ ] After a tool from outside Hersir in the session (not on Allow), Hersir's tools that change something are kept for Approve in the terminal's thread, with the window's previews; holds only the user clears stay refused
- [ ] If the spike shows the transcript can't be read in time, the fallback holds instead: a `PreToolUse` hook, or Claude Desktop's rule with its sentence above the pane; the card says which and why
- [ ] The session's tokens and cost count under the Chief's line in Usage; its limits feed Subscription limits
- [ ] `hersir-tui attach chief` relays the terminal raw (keys, output, resize), detaches with Ctrl+\ twice and leaves the Chief running
- [ ] The thread "Chief in the terminal" shows in the window's Chat list and Archive; quitting Hersir ends the session as it ends terminals

### Phase 2: acting on cards and runs

**T5. `hersir-tui` acts: cards, runs, holds and approvals** (frontend, To do; builds on T3)
- [ ] Move (`m`, `<`, `>`), comment (box or `$EDITOR`), new card and edit its fields (long text in `$EDITOR`), labels, priority, builds on, archive and restore, Move all and Archive all with the window's questions, tick and Undo
- [ ] Run, Stop, Continue with a note, Run this for me → Done, continue; Clear hold and OK
- [ ] Approve, Discard and Approve all on kept calls, in the Inbox, with their previews
- [ ] A refusal shows Hersir's sentence where the action was; nothing is changed by the TUI's own rules
- [ ] Each action shows in the card's activity as the window's does, and in Settings → Terminal app → Last actions

**T6. `hersir-tui`: Hersir's own chat with the Chief** (frontend, To do; builds on T3)
- [ ] Recent, Pinned and Archive (search); pin and unpin; rename
- [ ] The answer as it is written, with tool lines; Stop
- [ ] The queue: edit, remove, Send now; a stopped answer's queue waits for Send now
- [ ] Files by path (`Ctrl+O`), with the window's limits; `@` completion of tasks, projects, clients, agents, people and docs
- [ ] Runs on, and Answer on another account after a usage limit
- [ ] Kept calls under the answer with Approve and Discard; the marked chat's line; Waiting for your OK with OK
- [ ] A card id in the chat opens the card pane beside it

**T7. `hersir-tui` in tmux and Zellij; Changes and screenshots** (frontend, To do; builds on T5, T4)
- [ ] `hersir-tui up --tmux` and `--zellij` start a session with the Chief (`attach chief`), the board, the Inbox, and a pane per live run that opens when it starts and closes a minute after it ends, at most 4 (the rest as one tab)
- [ ] Open in terminal and open interactively (`cd <worktree> && claude --resume <id>`) open a new pane, never typing anything; without a multiplexer they print the command
- [ ] `E` opens a project's folder or a card's worktree in `$EDITOR` in a new pane; a worktree an agent works in is refused with the window's sentence
- [ ] A card's Changes: files and coloured diffs, `n`/`p`, a run's own changes, `o` to `$GIT_PAGER`
- [ ] Screenshots inline in kitty, Ghostty and WezTerm (and sixel terminals), else a list that opens each in the system's viewer
- [ ] Tested against a detached tmux on its own socket, never the user's

### Phase 3: headless, and the rest

**T8. The engine in a crate of its own, part 1: state, start and loops** (backend, To do; builds on T4)
Moves `AppState`, `open_data`, the loops of `lib.rs`'s `setup`, `notify`, and the `src-tauri` modules that don't import
Tauri into `crates/hersir-engine`; desktop notifications behind a trait; `src-tauri` keeps the window, tray, menu and
commands. No behaviour changes.
- [ ] `crates/hersir-engine` doesn't depend on Tauri, GTK or WebKit (`cargo tree -p hersir-engine` shows none)
- [ ] The desktop app starts, runs agents, chats and checks the board as before; all tests pass, moved where they belong
- [ ] `gizai_lib` re-exports what tests and examples used, so no test changes but its `use` lines

**T9. The engine, part 2: the commands' bodies as engine functions** (backend, To do; builds on T8)
- [ ] Each command on `ALLOWED` and `LOCAL` has its body in `hersir_engine::commands` as `fn(&AppState, …) -> Result<T, String>`; the Tauri command calls it
- [ ] Remote's dispatch and the client API run them without an `AppHandle`; the tests' mock Tauri runtime goes from those tests
- [ ] No answer, sentence or event changes (the existing contract tests pass)

**T10. `hersir-tui serve`: Hersir with no desktop** (backend, To do; builds on T9)
Contract C3 below.
- [ ] `hersir-tui serve` takes the data folder's lock, starts the loops and the socket, and serves the client API; a desktop app started on that folder says so, as decided in open question 3
- [ ] First start on an empty folder asks, as text, what onboarding asks; the terminal key is minted into the keychain
- [ ] Quitting it (`Ctrl+C`, `hersir-tui serve --stop`, SIGTERM) stops runs first as the app does; a crash is recovered at the next start
- [ ] Notifications: the Inbox's count and OSC 7501 to attached TUIs, a desktop notification through the terminal where supported, phone pushes when Remote is on
- [ ] `LOCAL` gains the Settings and agent commands of C3
- [ ] Docs: running it as a systemd user unit and a launchd agent; works over SSH on a server with no display (CI: Linux without a display)

**T11. `hersir-tui`: Settings, agents, teams, clients and projects, Memory, Usage, files** (frontend, To do; builds on T5, T10)
- [ ] The rows of §3.2 marked phase 3, each in its form there: forms, `$EDITOR` for long text, the browser for sign-ins and the Docs page, the desktop app for Memory's graph
- [ ] Usage with bars per day and the per-agent and per-project tables; subscription limits as gauges
- [ ] Every save shows Hersir's own refusals, as in the window

### The contracts

**C1, T2 → T3, T4, T5, T6, T7, T11: the client API** (`crates/gizai-mcp/src/client.rs`, used by both sides):

```rust
pub const PROTOCOL: &str = "hersir-client/1";

/// The client's first line.
#[derive(Serialize, Deserialize)]
pub struct Hello { pub token: String, pub protocol: String, pub app: String }        // app: "hersir-tui 0.23.0"

/// Hersir's answer to it, or `{"error": "<why>"}` and the connection ends.
#[derive(Serialize, Deserialize)]
pub struct Welcome { pub ok: bool, pub protocol: String, pub app: String, pub host: String, pub you_id: String, pub min_client: String }

/// Where Hersir listens for a data folder (moved from src-tauri/src/mcp.rs; the same path).
pub fn socket_path(data_dir: &Path) -> PathBuf;
/// The keychain account of the terminal key for a data folder: "terminal:<12 hex of sha256(data dir)>", service "Hersir".
pub fn key_account(data_dir: &Path) -> String;
```

Then JSON-RPC 2.0, one message per line, both ways:

```text
→ {"jsonrpc":"2.0","id":1,"method":"call","params":{"cmd":"<the window's command>","args":{<camelCase, as invoke>}}}
← {"jsonrpc":"2.0","id":1,"result":<the command's value>}
← {"jsonrpc":"2.0","id":1,"error":{"code":-32000,"message":"<sentence>","data":{"kind":"unknown"|"host_only"|"refused"|"failed"}}}
→ {"jsonrpc":"2.0","id":2,"method":"watch","params":{"events":["rows-changed","runs-changed","run-events","chat-changed","chat-events","update-changed"]}}
← {"jsonrpc":"2.0","id":2,"result":{"events":[…]}}
← {"jsonrpc":"2.0","method":"event","params":{"name":"<event>","payload":<the window's payload>}}
→ {"jsonrpc":"2.0","id":3,"method":"attach","params":{"terminal":"<id>"}}           ← result {} then:
← {"jsonrpc":"2.0","method":"terminal-output","params":{"terminal":"<id>","seq":<n>,"data":"<base64>"}}
→ {"jsonrpc":"2.0","id":4,"method":"detach","params":{"terminal":"<id>"}}
```

Files out: `open_file` and `screenshot_bytes` answer `{"path": "<absolute path>", "mime": "<type>"}`. `LOCAL` in phase 1:
`terminal_list`, `terminal_open`, `terminal_input`, `terminal_resize`, `terminal_ack`, `terminal_rename`, `terminal_close`,
`chief_terminal_open`. The terminal commands take the window's arguments (`src-tauri/src/terminal.rs:68-96`):
`terminal_input { id, data, binary }`, `terminal_resize { id, cols, rows }`, `terminal_ack { id, bytes }`.

**C2, T4 → T3, T7: the Chief's terminal**

```rust
#[tauri::command] pub async fn chief_terminal_open(st: State<'_, AppState>, cli: Option<String>, cols: u16, rows: u16)
    -> Result<ChiefTerminal, String>;
#[derive(Serialize)] #[serde(rename_all = "camelCase")]
pub struct ChiefTerminal { pub terminal: gizai_agents::terminal::TerminalSession, pub thread_id: String, pub session_id: String }
```

`cli`: a Coding CLI's id from Settings (a Claude Code account); None is the Chief's own. On `LOCAL`, never on `ALLOWED`.

**C3, T10 → T11: what `LOCAL` gains for Settings** (from `HOST_ONLY`, `dispatch.rs:405-445`): `add_agent`, `update_agent`,
`save_agent_mcp`, `save_agent_cli_tools`, `ask_cli_tools`, `save_clis`, `find_clis`, `detect_claude`, `detect_gh`,
`save_mcp_server`, `remove_mcp_server`, `list_mcp_tools`, `scan_claude_code_mcp`, `import_mcp_servers`, `mcp_sign_in`,
`mcp_sign_out`, `save_browser_entry`, `list_browser_tools`, `check_repo`, `check_agent_folders`, `list_old_worktrees`,
`remove_old_worktrees`, `remove_old_worktree_anyway`, `save_backup_settings`, `list_backups`, `editor_main`,
`editor_fetch`, `editor_update`, `team_templates`, `check_team_export`, `save_team_template`, `preview_team_template`,
`import_team_template`, `github_login`, `github_login_wait`, `github_login_cancel`, `bitbucket_save_login`,
`bitbucket_remove_login`, `docs_serve`, `claude_desktop_status`, `claude_desktop_connect`, `claude_desktop_disconnect`,
`onboarding_pending`, `finish_onboarding`, `skip_onboarding`. Each with the window's arguments. The updater, restore,
Hersir Cloud's sign-in and Remote's pairing stay with the desktop app.

---

## 7. Open questions

1. **Which Chief does the TUI open by default?** Claude Code CLI (interactive, your wish) or Hersir's own chat (every
   chat feature, phase 2)? *Recommendation:* Claude Code CLI in the Chief's pane; Hersir's chat a key away (`Tab`), both
   from phase 2.
2. **Should the Chief's Claude Code get Claude Code's full tools (Bash, Edit, Write)?** Hersir's chat gives it only Read,
   Glob and Grep, plus Web when on (`chat.rs:1529-1533`). In an interactive session Claude Code asks you before each Bash or
   Edit. *Recommendation:* Hersir's chat's set by default, and a switch in the Chief's form, "In the terminal: Claude
   Code's own tools too", off.
3. **When `hersir-tui serve` holds a data folder, what does the desktop app do on it?** *Recommendation:* in phase 3 it
   refuses to start with a sentence ("Hersir runs headless on this data (hersir-tui serve): use hersir-tui, or stop it
   first"); becoming a client of the service, as it is of another computer with Remote, only if you want both at once.
4. **Is phase 3 (Hersir on a server, no desktop) wanted soon, or only the terminal on your PC?** It decides whether T8 to
   T10 run beside phase 2 or wait. *Recommendation:* after phase 2, unless you plan to run Hersir on a server now.
5. **A Herdr plugin?** *Recommendation:* no plugin now: `hersir-tui` views run in Herdr panes and write OSC 7501; revisit
   when Herdr's socket has authentication and a 1.0.
6. **Is "Rex" Superlogical's Rex** (the terminal on libghostty, opened to everyone on 3 Dec 2026)? It is the only match I
   found. *Recommendation:* assume so; nothing in the plan depends on it beyond OSC 7501.
7. **Who builds the TUI cards?** They are screens, but in Rust. *Recommendation:* the Frontend Agent, with `cargo build`,
   `cargo test` and `cargo clippy` added to its allowed commands for this project (or a TUI Agent of its own).

---

## 8. Sources

All read on 7 December 2026.

**The tools Jefsev named, and the multiplexers**

- Herdr, repository and README: https://github.com/herdrdev/herdr
- Herdr's licence (Apache-2.0): https://raw.githubusercontent.com/herdrdev/herdr/HEAD/LICENSE
- Herdr's releases (v0.9.5, 14 Oct 2026; a preview on 5 Dec 2026): https://github.com/herdrdev/herdr/releases
- Herdr's install page (platforms, Windows): https://herdr.dev/tui/docs/install/
- Herdr's socket API (path, methods, `events.subscribe`): https://herdr.dev/tui/docs/socket-api/
- Herdr's agents (status detection): https://herdr.dev/tui/docs/agents/
- Herdr's integrations (`herdr integration install claude`): https://herdr.dev/tui/docs/integrations/
- Herdr's docs (plugins): https://herdr.dev/docs
- Herdr's site (the Herdr app, OSC 7501): https://herdr.dev
- Rex: https://superlogical.com/rex
- Rex's docs (CLI, Lua, the skill): https://superlogical.com/rex/docs
- Rex open to everyone, 3 Dec 2026 (platforms): https://superlogical.com/updates/rex-available-to-everyone
- The Program Status Protocol (OSC 7501), revision 0.4: https://www.superlogical.com/rex/docs/build/program-status
- tmux, repository (platforms): https://github.com/tmux/tmux
- tmux, releases (3.8): https://github.com/tmux/tmux/releases
- tmux, manual (control mode, commands, hooks, `allow-passthrough`): https://man.openbsd.org/tmux
- Zellij, repository (licence, plugins): https://github.com/zellij-org/zellij
- Zellij, releases (0.46.0, 0.46.1): https://github.com/zellij-org/zellij/releases
- Zellij 0.46, the inbox and OSC 7501: https://zellij.dev/news/terminal-inbox-session-previews/
- Zellij 0.44, native Windows and the new CLI: https://zellij.dev/news/remote-sessions-windows-cli/
- Zellij, CLI actions: https://zellij.dev/documentation/cli-actions
- Zellij, plugin pipes: https://zellij.dev/documentation/plugin-pipes
- Zellij, layouts: https://zellij.dev/documentation/layouts
- Zellij, inbox integrations (which agents write OSC 7501): https://zellij.dev/documentation/inbox-integrations.html
- WezTerm, releases: https://github.com/wezterm/wezterm/releases
- WezTerm, licence: https://raw.githubusercontent.com/wezterm/wezterm/main/LICENSE.md
- WezTerm, features: https://wezterm.org/features.html
- WezTerm, CLI: https://wezterm.org/cli/cli/index.html
- Windows Terminal, command line: https://learn.microsoft.com/en-us/windows/terminal/command-line-arguments
- ConPTY: https://learn.microsoft.com/en-us/windows/console/creating-a-pseudoconsole-session
- psmux: https://github.com/psmux/psmux
- Claude Squad: https://github.com/smtg-ai/claude-squad
- Agent Deck: https://github.com/asheshgoplani/agent-deck
- Vibe Kanban: https://github.com/BloopAI/vibe-kanban
- Crystal: https://github.com/stravu/crystal

**Claude Code**

- Permissions (MCP rules, precedence): https://code.claude.com/docs/en/permissions
- Status line (cost, rate limits, session id, transcript path): https://code.claude.com/docs/en/statusline
- MCP (server instructions, elicitation, `list_changed`): https://code.claude.com/docs/en/mcp
- Sessions (`--resume` of a `-p` session): https://code.claude.com/docs/en/sessions
- Agent SDK, TypeScript (the result message, `permission_denials`, the rate limit event): https://code.claude.com/docs/en/agent-sdk/typescript

**Libraries**

- Ink 8.0.0, MIT, Node 22 or newer: `npm view ink version license engines` (run 7 Dec 2026)
- Ink, repository ("Who's Using Ink?" lists Claude Code): https://github.com/vadimdemedes/ink
- How Claude Code is built (React and Ink, 23 Sep 2025, an interview): https://newsletter.pragmaticengineer.com/p/how-claude-code-is-built
- ratatui on crates.io (0.30.2, MIT): https://crates.io/api/v1/crates/ratatui
- ratatui, repository and maintainers: https://github.com/ratatui/ratatui, https://github.com/ratatui/ratatui/blob/main/MAINTAINERS.md
- crossterm on crates.io (0.29.0, MIT): https://crates.io/api/v1/crates/crossterm
- crossterm, repository (Windows support and tested terminals): https://github.com/crossterm-rs/crossterm
- tui-markdown (0.3.13): https://crates.io/api/v1/crates/tui-markdown
- tui-term (0.3.4, "work in progress"): https://crates.io/api/v1/crates/tui-term, https://github.com/a-kenji/tui-term
- vt100 (0.18.1): https://crates.io/api/v1/crates/vt100
- ratatui-image (12.0.0, its table of terminals): https://crates.io/api/v1/crates/ratatui-image, https://github.com/ratatui/ratatui-image
- Bubble Tea v2 versions: https://pkg.go.dev/charm.land/bubbletea/v2?tab=versions
- Glamour v2 versions: https://pkg.go.dev/charm.land/glamour/v2?tab=versions
- Lip Gloss v2 versions: https://pkg.go.dev/charm.land/lipgloss/v2?tab=versions
- Charm's licences: https://github.com/charmbracelet/bubbletea/blob/main/LICENSE, https://github.com/charmbracelet/glamour/blob/master/LICENSE, https://github.com/charmbracelet/lipgloss/blob/main/LICENSE

**Terminal images**

- Kitty's graphics protocol (which terminals use it; Unicode placeholders and tmux): https://sw.kovidgoyal.net/kitty/graphics-protocol/
- Ghostty 1.4.0 release notes: https://ghostty.org/docs/install/release-notes/1-4-0
- Konsole's kitty graphics merge request (experimental): https://invent.kde.org/utilities/konsole/-/merge_requests/594
- foot (sixel): https://codeberg.org/dnkl/foot
- Windows Terminal Preview 1.22.2362.0 (sixel in Terminal and conhost): https://github.com/microsoft/terminal/releases/tag/v1.22.2362.0
- tmux's CHANGES (sixel in 3.4, `allow-passthrough` in 3.3): https://raw.githubusercontent.com/tmux/tmux/master/CHANGES

**Claude Code, read 7 Dec 2026**

- Hooks (the 34 events; common input fields; the transcript may lag): https://code.claude.com/docs/en/hooks
- Channels (research preview): https://code.claude.com/docs/en/channels
- MCP Apps (Claude Code doesn't render the view): https://claude.com/docs/connectors/building/mcp-apps/quickstart
