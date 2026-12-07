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

- **Feasible, yes.** Hersir's engine (the run loop, the Chief's chat, the board check, the Chief's 49 tools, kept calls)
  already lives in `src-tauri` files that don't import Tauri at all (§3.3). A terminal app is a new *client*; the work is
  in giving it an API and a screen, not in rewriting what Hersir does.
- **Recommended (§4, option D): one client API, served first by the desktop app, later by a headless Hersir.** Phase 1
  opens Remote's allowlist and event stream (`src-tauri/src/remote/dispatch.rs`, `events.rs`) to a local `hersir-tui` on
  the user-only socket `hersir-mcp` already dials, with a key of its own. Phase 3 moves the engine into a crate so
  `hersir serve` can run it with no desktop (a server, SSH). The TUI doesn't change between the two.
- **The Chief on Claude Code CLI works today in a rough form** (Claude Desktop's key in Claude Code's own settings,
  [V] in the code, not tried). The recommended form has Hersir start interactive `claude` in one of its own terminals, with a
  key bound to that process tree (as chat turns have, GA-266), so kept calls, marked chats and usage still work (§3.4).
- **Agents' runs stay headless** (stream-json): the result line, refusals, limits, memory and CPU caps all depend on it.
  A pane shows a run's live output; "open interactively" (`claude --resume`) stays the hand-over after a run (§3.6).
- **The TUI: ratatui** (Rust, MIT), beside the crates, sharing `gizai-core`'s types (§3.5). It fits tmux, Zellij,
  Herdr and Rex as a plain program in a pane, and reports status with OSC 7501, which Herdr, Rex and Zellij 0.46 read (§3.6).
- **Size:** about 11 cards in three phases, roughly 17 to 22 agent hours with QA (§3.9, §6). Seven open questions (§7).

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
| The board check (heartbeat), every N minutes | `src-tauri/src/board.rs:124`, the minute tick `lib.rs:923-931` | Runs in Hersir as now (desktop or `hersir serve`), whoever watches; its Question and Approval chats land in the Inbox | same | 1 |
| Agents ask the Chief first | `src-tauri/src/ask_lead.rs` | Unchanged; "With the Chief" on the card | same | 1 |
| The Inbox: chats that wait, Run this for me, held cards, Review and Deploy | `src-tauri/src/notifications.rs`, `TasksPage` `inboxFor`, tool `read_inbox` | A pane and a count in the status bar (§3.5) | same | 1 |
| Desktop notifications | `notifications.rs:434` (`real`) | From the desktop app while it runs. From `hersir serve`: the terminal's bell and a desktop notification through the terminal (OSC 9 or OSC 777, where the terminal supports it), agent status by OSC 7501 for Herdr, Rex and Zellij, and phone pushes (GA-399) when Remote is on | adapted | 1 (status), 3 (serve) |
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
| Updates | `src-tauri/src/update.rs` | The status bar says an update is there; the desktop app installs it. `hersir serve` gets `hersir update` (§3.7) | handed off (desktop) / adapted | 3 |
| Backups: folder, when, keep, Back up now, Restore | `src-tauri/src/backups.rs`, `restore.rs` | Settings and Back up now in the TUI; Restore needs a restart of the program that owns the data: the desktop app's, or `hersir serve`'s | adapted | 3 |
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
| The window and the tray | `lib.rs:532-577` | No tray in a terminal; `hersir serve` runs as a user service (§5) | not applicable | 3 |

**The Editor, the Terminal and Onboarding** (`docs/features/editor-and-terminal.md`, `docs/install.md`)

| Feature | Where | Terminal form | Verdict | Phase |
|---|---|---|---|---|
| The Editor: tree, tabs, save, Go to file, search, Open in | `src-tauri/src/editor.rs`, `crates/gizai-agents/src/editor.rs` | `$EDITOR` (Neovim, Helix, Micro…) in a new pane, in the project's folder or a card's worktree. The read-only rule while an agent works stays: the TUI refuses to open a worktree an agent works in, with the window's sentence | handed off (`$EDITOR`) | 2 |
| Behind main, Fetch, Update | `editor_main`, `editor_fetch`, `editor_update` | "3 behind" on the project's row; `U` updates with the same rules | same | 3 |
| Terminals (sidebar, own page, layouts, in the Chat) | `src-tauri/src/terminal.rs`, `crates/gizai-agents/src/terminal.rs` | The multiplexer's panes and the terminal's own tabs. Hersir's own terminals stay the desktop app's; `hersir attach <id>` can show one in a pane (§5.3) | handed off (multiplexer) | 2 |
| Onboarding: first screen, CLIs, welcome chat, Restore from Hersir Cloud | `src-tauri/src/onboarding.rs`, `src/pages/OnboardingPage.tsx` | `hersir serve` on an empty data folder asks the same steps as text prompts; with the desktop app installed, onboarding stays there | adapted | 3 |
| The tour | `src-tauri/src/tour.rs` | `?` shows the keys instead | not applicable | — |
| Search and the command palette (Ctrl+K) | `src/components` | `:` or `Ctrl+K` opens a palette of commands and items | adapted | 1 |

What this adds up to: of ~75 rows, about 35 are **same**, 32 **adapted**, and 8 **handed off**, all for a clear reason
(a rich editor, a browser page, an image viewer, a graph). Nothing core is left out. [I: my count of the rows above]

### 3.3 Where the logic lives (question 2)

**The crates** hold the data and the parts that start programs; **`src-tauri`** holds the engine that ties them into
Hersir's behaviour, and the Tauri adapter around it.

| Part | What a terminal client needs from it | Tied to Tauri or the webview? |
|---|---|---|
| `gizai-core` | Its model types (`Task`, `TaskFilter`, `Project`, `ChatMessage`…, `crates/gizai-core/src/model.rs`) to decode answers. Only through Hersir, never its own database connection (§4, option C). | No: "Never imports Tauri" (`crates/gizai-core/src/lib.rs:1`). [V] |
| `gizai-agents` | Nothing directly. Its `terminal.rs` (portable-pty) is what Hersir uses to host the Chief's interactive Claude Code (§3.4). | No (`crates/gizai-agents/src/lib.rs:1-6`). [V] |
| `gizai-docs` | Nothing: the Docs page is handed to the browser. | No. [V] |
| `gizai-mcp` | Its socket code: the hello line (`lib.rs:328-337`), the Windows pipe's user checks (`lib.rs:339-…`), and the shim. The client API reuses the same socket. | No. [V] |
| `gizai-cloud-client` | Nothing for a local TUI. | No ("No Tauri", `lib.rs:1-2`). [V] |
| `src-tauri` engine: `runs.rs`, `chat.rs`, `board.rs`, `ask_lead.rs`, `pending.rs`, `pulls.rs`, `tools/*` (49 tools), `mcp.rs`, `code.rs`, `mcp_servers.rs`, `memory.rs`, `limits.rs`, `clis.rs`, `restore.rs`, `update.rs`, `remote/{events,noise,pairing,doorbell,files,push}.rs` and 20 more | Everything a user does goes through these. A client needs them to *run somewhere*: in the desktop app now, in `hersir serve` later. | **No: none of these files imports Tauri** (`grep -L "tauri::\|AppHandle"` over `src-tauri/src`: 44 of the 68 files). They work on `AppState` and tell screens what changed through one callback, `AppState::notify` (`lib.rs:107`, GA-344). [V] |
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
  Claude Code gets the tools and answers in words. [V the code; I that Claude Code declares no MCP Apps support]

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
Code's servers started, as a run's is (`docs/features/cli.md:34`). [I: design; each piece exists, the combination is new]

What that gives over the rough form: a key of its own that dies with the session (no file holds it for long); only this
session has the Chief's tools; Hersir knows the session id, so it can read the session's transcript as it reads a chat
turn's stream, for the marks and usage below; and Hersir can stop it (`Tree::end`) when you quit.

#### What changes against Hersir's own chat, item by item

| Item | Hersir's chat today | The Chief on Claude Code CLI (recommended form) | Verdict |
|---|---|---|---|
| **Kept calls, and Approve after a tool from outside Hersir** | Hersir reads each answer's stream, sees every tool the Chief used, and once one came from outside Hersir it marks the chat for good: from then on the Chief's changes wait under the answer for Approve (`chat.rs:223-251`, `:283-327`, `:380-393`; `pending.rs`). [V] | Claude Desktop's model applies to the rough form: Hersir can't see what else the client used, so nothing is kept, and the client's own Allow prompt is the check (`tools/mod.rs:213-230`). [V] In the recommended form Hersir picks `--session-id`, so it can tail the session's transcript (`<CLAUDE_CONFIG_DIR>/projects/<folder>/<session>.jsonl`) and mark the terminal's own chat thread as `chat.rs` does; each Hersir call carries Claude Code's tool-use id (`_meta` `claudecode/toolUseId`, `tools/mod.rs:118`), which `wait_shown` already matches against a stream. A marked session's changes are then kept for Approve in that thread, and Approve and Discard work from the TUI's Inbox and the desktop app. [I: the transcript's place and format are Claude Code's, not documented as an API; a spike must check that a tool use is in the transcript before its MCP call arrives. A `PreToolUse` hook is the fallback: it gets the session id and transcript path] | adapted (needs the spike) |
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

What it costs: each message uses Claude once, on the account of the pane (Hersir's chat also uses Claude once per
answer). `ask_chief` from the pane uses it twice, as from Claude Desktop (`docs/features/claude-desktop.md:74`). [V]

### 3.5 The board, a card and runs in a terminal (question 5)

⟦TUI-LIBRARY⟧

### 3.6 Multiplexers and agent runners (question 6)

#### What each one is

| Tool | What it is | Licence, latest release | How another program drives it | Status of agents | Windows |
|---|---|---|---|---|---|
| **tmux** | The classic multiplexer: sessions, windows, panes, detach and attach. | ISC; 3.8 (9 Sep 2026) | `new-window`, `split-window`, `send-keys`, `capture-pane -p`, `pipe-pane`, hooks (`pane-exited`, `alert-bell`); control mode `tmux -C`/`-CC` streams `%output` and wraps answers in `%begin`/`%end` | None of its own | No: not native. psmux (MIT, Rust, on ConPTY) is a tmux-compatible program for Windows that reads `.tmux.conf` |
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
reads it, and Claude Code from 2.1.295 and Codex CLI from 0.163.0 write it. Whether tmux passes it through to the outer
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
| **Refused calls** | Listed per run from the stream's `permission_denials` ("Refused in this run", `docs/features/tools.md:116-124`). [V] | Not reported in a structured way; at best read back from the transcript. [I] |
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
| Over SSH into the computer | Yes, as the same user: the socket is there in the SSH session too (with `pam_systemd`, the same `XDG_RUNTIME_DIR`) [I] | Yes [I] | Through OpenSSH for Windows the pipe is reachable as the same user [I]; a remote pipe client is refused by design (`reject_remote_clients`, `mcp.rs:166`), which SSH isn't |
| Multiplexer | tmux, Zellij | tmux, Zellij | Zellij (native since 0.44), psmux; Windows Terminal's `wt.exe` can open panes but not read them |
| The Chief's interactive Claude Code | In a Hersir terminal (portable-pty) | The same | ConPTY, as Hersir's terminals already use (`docs/PLATFORMS.md:51`); Claude Code on Windows needs Git Bash, which Settings → Coding CLIs already checks (`docs/PLATFORMS.md:70`) |
| Inline images | kitty, Ghostty, WezTerm, foot (sixel), Konsole | kitty, Ghostty, WezTerm, iTerm2 | Windows Terminal (sixel) ⟦CHECK⟧; else the system's viewer |
| `hersir serve` (phase 3) | A systemd user unit | A launchd agent | A Scheduled Task at logon, or just a console window; not a Windows service (services run as another user, without your keychain or CLIs) [I] |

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

⟦PHASES⟧
