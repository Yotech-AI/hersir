# Hersir

Hersir is Jeffrey's (they/them) desktop app: clients, projects and tasks, worked on by local Claude Code agents. It is built with Tauri 2, a React/TypeScript UI, Rust core crates and local SQLite. Jeffrey uses the installed Hersir every day, and Hersir's own agents now work on this repository.

## Start here

1. `docs/HANDOFF-2026-10-07.md`: what is built, where it stands, and the decisions so far.
2. `README.md`: what Hersir does, how a card moves, and the Development section (commands and repository layout).
3. `docs/v0.3-notes.md`: the latest build notes, rulings, deferred minors and Jeffrey's answers.
4. Then the code that your card touches, and its tests.

Background, only when the card needs it:

- `docs/superpowers/specs/` and `docs/superpowers/plans/` (the chat feature's spec and the plans);
- `docs/PAID-FEATURES.md`;
- `design/` (tokens and the design system generator).

## Never

- **Never touch the Hersir Jeffrey uses.**
  - Don't run `./install.sh`.
  - Don't start `~/.local/bin/hersir`, `~/.local/bin/gizai` or anything in `~/.local/lib/hersir` or `~/.local/lib/gizai` (an install from before 0.17.0 keeps that folder and gets the hersir names in it).
  - Don't open, copy or change `~/.local/share/gizai`: that is their real data, and an older build refuses a newer database.
  - Test Hersir's own update only with a scratch install and a fake release, with `HOME` and `XDG_DATA_HOME` in the scratch folder too (`docs/RELEASING.md` → Testing an update).
- **Never write to the user's real CLI settings.** A run's `HOME`, `CLAUDE_CONFIG_DIR` (like `~/.claude-2`) and `CODEX_HOME` are the real ones: a test or throwaway program that reads or writes settings first sets all three to a fresh temp folder, and checks each path it writes is inside it.
- **Never start a GUI on Jeffrey's screen.** UI tests run headless in `cage` (`scripts/ui-test.sh`, `scripts/shot-cage.sh`).
- **Never kill by process name or pattern** (`pkill`, `killall`): end only the exact PIDs you started.
- **Never run against Brave or its profile.**
- **No `git push`, no remotes, no GitHub posts.**
- **Never write in `~/.claude`.** Never run `src-tauri/examples/chat_probe.rs`: it spends money and writes a session there.
- **No sudo and no global installs.** If a system package is needed, finish what you can and ask for the exact command in `run_for_me` on a `needs_decision` result line (Run this for me): Jeffrey runs it and presses Done, continue, which resumes your run.
  - A `run_for_me` command works in fish: a plain command, or the whole of it in `bash -c '…'`. Never `$?`, a bare `VAR=value`, heredocs, `[[ … ]]` or `if …; then`.

## Working rules

- **Commands:** run `source scripts/env.sh` before any cargo or npm command. In a worktree it shares the main checkout's download caches, and it uses `sccache` when that is installed.
  - Before changing `HOME` for a build or a run, set `RUSTUP_HOME` and `CARGO_HOME` to their current folders, and call cargo by its real path, not a mise shim. A tool that starts to install or download: stop it and say so.
- **Layering:**
  - Core logic lives in `crates/` and never imports Tauri.
  - `src-tauri/` is a thin adapter.
  - The UI talks to it only through `src/api.ts`.
  - A removed Tauri command also leaves `ALLOWED` or `HOST_ONLY` in `src-tauri/src/remote/dispatch.rs`, `src/api.ts`, `src/types.ts` and the `*Contract.test.ts` that pins it; a new one goes on one of the two lists.
  - The Coordinators' board-check rules are a prompt in `src-tauri/src/chat.rs`, not `seed.rs`.
  - `TasksPage` is in the start bundle: what it shares with the chat's text box loads with `import()`.
- **TDD:** write the failing test first and watch it fail. Before you say you're done, run:
  - `cargo test --workspace`
  - `npm test`
  - `npm run build`
  - `scripts/ui-test.sh` when the UI changed

  The tests use fake CLIs (`crates/gizai-agents/tests/fake-claude*`, `fake-acp.cjs`), never a real one.
  New integration tests go in the crate's `tests/it/` as a module, with a `mod` line in `tests/it/main.rs` (one test program per crate); only a file whose tests change process-wide state (`std::env::set_var`, `set_current_dir`) or count on it, or push commands to a memory limit (`run_memory_test`, `run_memory_flow_test`), goes in `tests/` as a program of its own.
- **Pinned texts:**
  - `docs/features` texts are pinned word for word by `scripts/*-docs.test.mjs`: change a doc and its test together. `scripts/chief-docs.test.mjs` fails on a new lower-case `chief` code span until its allowed list has it.
  - Settings texts are one line of about 80 characters (`src/pages/SettingsTexts.test.ts`).
  - Every localStorage key is in `src/rebrand.test.ts`; that storage survives restarts and updates.
- **Migrations:** a new one takes the next number in `crates/gizai-core/migrations` and raises `SCHEMA_VERSION` in `crates/gizai-core/src/db.rs`; about 20 core tests pin it or the `hersir-before-vNN` names.
- **Agent instructions:** saved ones don't follow the seed. A changed instruction line needs a step at start that replaces the old text, word for word, with the new.
- **Release build:** always use `npm run tauri build -- --no-bundle`. A plain `cargo build --release -p gizai` can produce a binary that loads the dev URL.
- **Linux, macOS and Windows:** Hersir builds and runs on all three, and CI tests it on each. `docs/PLATFORMS.md` lists what differs.
  - Put code for one system behind `cfg(unix)`, `cfg(windows)` or `cfg(target_os = …)`, and leave Linux's behaviour as it is.
  - Start programs with `gizai_agents::os::command` (on Windows it finds `.cmd` shims and opens no console window). Start an agent's or a build's whole process tree with `os::spawn_tree`, and end it with `Tree::end`, never with `libc::kill`.
  - Tests that need a Unix shell, signals or Unix permissions go behind `#[cfg(unix)]`.
- **Git:** `main` is development (cards start from it); `production` is the released code, protected, changed only by a pull request from `main`. A release is a `vX.Y.Z` tag on `production`, which every installed Hersir offers as an update (`docs/RELEASING.md` says how and when). Work on your card's branch. Commit as you go: Hersir stops a run at its limits. Write commit messages in plain English that say what changed for the person using Hersir.
- **Writing:** UI text and docs are plain and short, in sentence case, and say what happens. No Inbox, New task or New chat: those words don't come back.
- **Design rules:**
  - teal `--live` only for an agent working now;
  - gold `--needs` only for "needs you";
  - dark first, blue accent;
  - fonts Atkinson Hyperlegible Next and Mono;
  - a status shown by colour also gets a dot: projects have colours of their own, orange among them.

## CI

- CI runs `npm test` and `cargo test --workspace --no-fail-fast`, not `scripts/ui-test.sh`: a card's pull request on ubuntu-24.04 and windows-latest, main on macos-15 too; docs only: no cargo. Read `CI result`. A card's branch gets CI only once its pull request opens, after QA passes. A re-run tests the old merge commit: after main moves, merge main in.
- A CI job goes in `CI result`'s `needs` (`scripts/ci-result.mjs` if it may skip) and in `docs/RELEASING.md`. A push over HTTPS that changes `.github/workflows` is refused (no workflow scope): say so in your hand-over.
- Fail by chance (re-run it once the run is done): on macOS `builds_on_flow_test::b_starts_by_itself_once…`, `run_commits_test::a_card_run_a_previous_gizai_left_running…`, `remote_flow_test::the_commands_answer_with_5_8s_types…` and `mcp_socket_test::a_turns_token_works…`; `mcp_oauth_test::finish_gives_up_after_its_timeout…`; `release_update_test::a_zip_build_unpacks…` ("Text file busy"); `ht7_waiting_items_test::at_the_start_the_chats_the_chief_started…` (a tie within a millisecond); on Windows `cloud_flow_test::…back_up_now_puts_the_snapshot…`.

## On this computer

- Fail on any card (CI decides): `first_start_test` and `login_path_kept_test` (claude and codex are in /usr/bin); the memory-limit tests (`run_memory_test`, `run_memory_flow_test`, `run_leftovers_test`) time out; `claude_memory_switch_test`, `hand_flow_test`, `docs_server_test` and `git_folder_flow_test` fail in a run's own environment and pass with a `GIT_CONFIG_GLOBAL` file with the `user.name` CI sets, an empty `XDG_CONFIG_HOME` and `CLAUDE_CODE_DISABLE_AUTO_MEMORY` unset; `ht1_start_test`'s terminal tests pass with the system python3 first on PATH.
- A linker killed by signal 9 is out of memory: use `-j 4` or `-j 2`. `npm test` while cargo builds gets killed too (exit 137).
- `scripts/ui-test.sh` takes about 5 minutes once the release app is built: run nothing heavy beside it. Its memory graph-a and `terminal:picker` starts fail by chance at times: run them alone again and name them.
- `shot-cage.sh`, `perf.sh`, `close-save-test.sh`, `single-instance-test.sh` and `quit-test.sh` can get stuck in a worktree (python3 and node are mise shims here).

## GUI and browser tests (Jeffrey's rules, 2026-10-05)

- Run GUI and browser tests headless or inside `cage` with the headless backend, never on Jeffrey's screen or workspaces.
- Never run anything against Brave or its profile.
- Never `pkill`/`killall` or kill by process name or pattern: end only the exact PIDs you started.
- Why: Brave quit during Chromium test runs on 2026-10-05, and Jeffrey asked for safer tests.
- Don't suggest removing `nvidia-utils`: Hyprland depends on it on this PC. The launcher sets `__EGL_VENDOR_LIBRARY_FILENAMES` to Mesa instead.

## Keeping this file

- For every coding agent and person: how to set up, run, test and build; the layout; conventions; gotchas; what never to do.
- Not here: history, decisions and their reasons (Docs → Decisions), long how-tos (docs/), anything about one card, secrets.
- At most 10,000 characters of this project's own text. Add a line in its section in the pull request that needs it; make room by cutting what is no longer true.
