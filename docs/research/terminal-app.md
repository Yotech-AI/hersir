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
