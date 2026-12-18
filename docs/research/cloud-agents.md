# Cloud Agents: a runner on a server of the customer's own that takes a workspace's cards

Research for HT-141 (card HT-g of the Teams research's section 8) by the R&D Agent, 18 December 2026. A plan to decide
on, not a build: no code, migration or design was changed, and no card was made.

- **[V]** = verified: in this repository (a file and line, on main at `1b6de552`, Hersir 0.30.0, schema 33), in the
  Hersir Cloud server's repository (project HC, `/home/jefsev/Herd/hersir-cloud` at `66fcaf7`, read only), or on a
  primary source listed in [Sources](#10-sources) with the date it was read. **[I]** = my judgement.
- **T** is the Teams research, `docs/research/hersir-cloud-teams.md` (HT-131), cited with its section (T 3.8 is its
  section 3.8). It is not on main yet: this document read it on its branch, at `e9d14410`. **P** is the one-person plan,
  `docs/research/hersir-cloud-personal.md`.
- **Words.** A **runner** is a Hersir without a window on a server of the customer's own (a VPS, a spare PC, a machine
  in their office), which takes a workspace's cards and runs them with its own agents. A **pool** is a workspace's
  runners that take anyone's cards; an **own runner** takes only its member's. *Workspace*, *member*, *shared project*
  and *take* are T's words. Section 11, D9, asks which word the screens use.

## 0. What this plan starts from

**Jefsev's decision 0005 (18 December)**, as the card gives it: option B of the Teams research is approved, and all its
phases start now (T11 c). The decision record itself lives in Hersir's own data (Docs → Decisions), which this run may
not open, so this document takes the card's words. Where it compares prices with "decision 0005's Team plan", it uses
T's recommended Team plan (T6 a: €10 a seat a month billed yearly, €12 monthly, at least 2 seats, without VAT, viewers
free up to 10, a seat includes Personal); if 0005 took another option, section 3.5 still holds with that price.

**What Teams already settled for this phase** (T 3.8, and its phase 4) [V, T]:

| T 3.8 | What it means here |
|---|---|
| 1. A claim names a computer (a `device`), not a person; a runner is one more kind of device | a runner claims cards with the same call as a member's computer, `POST /workspaces/{ws}/claims` (T 5.3) |
| 2. A card is complete on the server: text, acceptance, comments, builds-on, batch; the shared project has its repository's link and main branch | a runner needs nothing from a member's computer to start a card |
| 3. One shape of run summary, whoever ran it | a runner reports exactly what a member's computer reports (T 3.2) |
| 4. Taking is the act that starts work, and a role may take | sending a card to a runner is a kind of taking (3.3 below) |
| 5. The engine stays in the core, which never imports Tauri, so a headless Hersir can run it | partly true today: section 2.3, item 1 |
| 6. Left open: where the CLI's login comes from, sealed to the runner; its sandbox; how a server of yours connects | the questions of this document |

**Rules that hold** [V]: Hersir never sells or intermediates inference: "Agents keep running on each user's own Claude
Code login or API key" (`docs/PAID-FEATURES.md:22`), "No Claude or Codex credentials ever leave the user's machine"
(`:88`), and Phase 4 is "a headless core, without the UI, on the customer's own server, logged in to their own `claude`"
that "connects out to Hersir Cloud over a websocket" (`:151-158`). Hosted sandboxes on Hersir's servers are "not
planned" (`:158`). The roadmap says: "**Cloud Agents**: Your agents keep working on a server of yours, connected through
Hersir Cloud." (hersir.dev/roadmap, as T 3.0 read it on 2026-12-18.)

**Where Teams stands** [V, `git branch`]: none of T's phases is built. HT-135 (HT-c part 1, the sharing schema) has its
branch and no commits yet. So every card here that needs a workspace, shared projects or claims on the server comes
after T's phase 3 (HC-d and HT-e); section 6 says which can start before.

## 1. Summary

_Written last; see the end of this run._

## 2. The project now

### 2.1 What Hersir does for its users

Hersir (0.30.0, `src-tauri/tauri.conf.json:5`) is a desktop app for Linux, macOS and Windows: clients, projects and
cards on a board, worked by the user's own coding CLIs (Claude Code, Codex and others over ACP) in git worktrees, with
one chat with the Chief and a Coordinator per project [V, `README.md`, T 2.1]. Hersir Cloud (Hersir Personal, €5 a month)
adds Cloud Backup, end to end, and Hersir on your other devices (Remote): another computer or app.hersir.dev sends a
host's own commands to it through a relay the server can't read (`docs/remote.md:1-9`) [V]. Teams (decision 0005) adds
workspaces with shared projects whose board lives on Hersir Cloud, and members whose own computers take and run cards
(T 3.0). Cloud Agents adds a computer that is nobody's desk: a server that takes cards by itself.

### 2.2 How it is built

| Part | What it does | Where |
|---|---|---|
| Core | SQLite store, the workflow, runs and claims, the Chief's chat; never imports Tauri | `crates/gizai-core` (schema 33, `src/db.rs:17`) |
| Agents | starting CLIs and reading their streams, worktrees, prompts, limits on memory and CPU, the keychain | `crates/gizai-agents` |
| Cloud client | Hersir Cloud's API, Cloud Backup, keys, Noise, the relay, the Pusher client for Reverb | `crates/gizai-cloud-client` |
| App | the Tauri program `hersir`; also the run engine (`runs.rs`, 2,558 lines), the chat (`chat.rs`, 3,748), pull requests (`pulls.rs`), Hersir Cloud (`cloud.rs`) and Remote's host and device sides (`remote/*`) | `src-tauri/src` |
| UI | React; talks to the app only through `src/api.ts`; the same `src/` built for app.hersir.dev | `src/`, `src/web/*` |
| Server | Laravel 13 with Fortify, Passport 13.12, Cashier, Reverb; SQLite with Litestream to R2 in the EU; one Forge VPS in Frankfurt | `hersir-cloud`, `PROTOCOL.md`, `RUNBOOK.md` |

[V for every row: the files named, `hersir-cloud/composer.lock` for Passport.] Tests, build and release:
`cargo test --workspace`, `npm test`, `npm run build`, `scripts/ui-test.sh`, CI on three systems, a release is a signed
`vX.Y.Z` tag on `production` with ready-made builds for Linux x86_64, macOS arm64 and Windows (`AGENTS.md`,
`docs/RELEASING.md`, `docs/PLATFORMS.md:10`). The server is tested with Pest (`hersir-cloud/AGENTS.md`).

### 2.3 What Cloud Agents touches, and what the code says about it

1. **The run engine works without a window, but lives in the Tauri program** [V]. `src-tauri/src/runs.rs:1-3`:
   "Usable without a Tauri app (tests): everything the UI needs to hear goes through `AppState::notify`", and
   `test_state` builds a whole `AppState` with no Tauri app (`src-tauri/src/lib.rs:647-680`). But `runs.rs` uses about 19
   other modules of the same crate (`run_memory`, `run_cpu`, `pulls`, `git`, `clis`, `batches`, `screenshots`, …; a
   `grep` of `crate::` in it), and the loops that make Hersir work by itself (the queue and board check every minute, the
   pull request check, the worktree sweep, housekeeping) are started inside Tauri's setup (`lib.rs:739-1015`). So a
   program that reuses the engine today links the Tauri crate, whose Linux build needs WebKitGTK 4.1's library to start
   (`install.sh:175`, `docs/PLATFORMS.md:117`), even if it never opens a window.
2. **`hersir --background` is not a server mode** [V, `lib.rs:711-760`]: it starts Hersir with its window hidden, with
   the tray, the webview and a display. A server has no display [I].
3. **Signing in needs a browser on the same computer** [V]: OAuth with PKCE and a loopback redirect to
   `http://127.0.0.1:<port>/callback` (`hersir-cloud/PROTOCOL.md:31-55`). Passport 13.12 ships the device authorization
   grant (RFC 8628), but Hersir Cloud turns it off on purpose: "Hersir signs in with the authorization code grant (PKCE)
   only" (`hersir-cloud/app/Providers/AppServiceProvider.php:31-33`).
4. **A device has a kind, and belongs to an account** [V]: `POST /devices` takes `kind` `"desktop"` or `"web"`
   (`PROTOCOL.md:111`); the `devices` table keeps `kind` as a string and `user_id` as a required account
   (`database/migrations/2026_11_20_161039_create_devices_table.php`). A computer's token is a Passport personal access
   token named `device:<id>`, scope `cloud`, valid a year (`PROTOCOL.md:117-121`, `AppServiceProvider.php:100-113`).
5. **Hersir's secrets need a desktop keychain** [V]: the Secret Service on Linux; without one Hersir says "No keychain is
   running (Secret Service): start one, like GNOME Keyring or KeePassXC" (`crates/gizai-agents/src/secrets.rs:1-2, 33`).
   The file stand-in is for debug builds and tests only (`secrets.rs:491, 573`; `docs/agent-tools.md:37`). A server has
   neither, so a runner needs a store of its own.
6. **Hersir never holds a CLI's login** [V]: it starts your CLI, which reads its own login. A run's environment loses
   every variable with a secret's name (`_API_KEY`, `_TOKEN`, `SECRET`, `PASSWORD`, `AWS_`), except the ones its own CLI
   signs in with (`crates/gizai-agents/src/run_env.rs:11-14, 31-46`): for Claude Code `ANTHROPIC_API_KEY`,
   `ANTHROPIC_AUTH_TOKEN`, `CLAUDE_CODE_OAUTH_TOKEN` and five more (`kinds/claude_code.rs:36-39`), for Codex
   `OPENAI_API_KEY`, `CODEX_API_KEY`, `CODEX_ACCESS_TOKEN` (`kinds/codex.rs:68`). One gap: a key typed into a CLI's
   environment lines in Settings → Coding CLIs is saved in the `clis` setting, in SQLite (`crates/gizai-core/src/
   clis.rs:41-42`), kept to this computer (`scope.rs:17`) but in its database and its backups. A runner must not keep a
   key that way.
7. **What a run may do is the CLI's business, and a question waits for you** [V]: a Claude Code run takes the permission
   mode of your own Claude Code settings, else `acceptEdits` (`src-tauri/src/runs.rs:1548-1556`,
   `claude_settings.rs:8`), and asks in the chat before anything your rules don't allow (HT-19). A Codex run works in
   Codex's `workspace-write` sandbox, which may write the worktree, the parts of the git folder a commit writes and the
   run's temp folder, with the network on (`kinds/codex.rs:84-105`). Hersir doesn't turn on Claude Code's own sandbox:
   that is up to your settings. A run nobody watches gets Deny at once: "Denied: nobody watches this run, so nobody can
   allow this here. Go on without it." (`src-tauri/src/asks.rs:6-7, 32`).
8. **The limits Hersir already enforces** [V]: minutes and tool calls per run (90 and 200 by default,
   `runs.rs:22-25`), a dollar cap per Claude Code turn (`--max-budget-usd`, `kinds/mod.rs:57`), runs at once (3), memory
   for all runs and per run, and CPU and disk weights and a CPU quota, in a systemd slice on Linux
   (`crates/gizai-agents/src/run_memory.rs:1-20`), and no new start while the computer is busy (`docs/PLATFORMS.md:111`).
   A runner keeps all of them and adds a workspace's.
9. **Claims are local; Teams adds the server's** [V]: a run claims its card in the same write that makes the run, with a
   50-minute lease (`crates/gizai-core/src/runs.rs:9, 22-60`). T's phase 3 adds a claim on the server before any run of
   a shared card (T 3.3, `POST /workspaces/{ws}/claims`).
10. **The end of a run pushes the branch, and Hersir opens the pull request with `gh`** [V]: "agents need no GitHub
    login" (`src-tauri/src/pulls.rs:1-7`); the push goes over SSH with your keys or over HTTPS with gh's login. A runner
    needs a git login and a gh login of its own.
11. **Text from outside is data** [V]: a run whose CLI can reach the web gets the line that says so (`runs.rs:1582`,
    `gizai_agents::mcp_run::UNTRUSTED`). A card written by another member is one more such source (T's risk 3).
12. **Remote's host side runs Tauri commands** [V]: a device's call runs "the same function as `lib.rs`'s
    `generate_handler!` with `app.state()` and `app.clone()`" (`src-tauri/src/remote/dispatch.rs:13-16`), through
    `tauri_runner` (`:621`); tests give a `Runner` of their own (`:48`). A runner managed through Remote would need its own
    runner of those commands, without Tauri.
13. **Team templates carry agents and nothing secret** [V]: a `.hersir-team.json` holds columns, agents (settings and
    instructions), labels and branches, and never "an agent's folders, MCP server settings …, a CLI's id, program or
    account, … clients, projects, cards, memory notes, runs and spend" (`docs/team-template-format.md:3-9`). A ready way
    to give a runner its agents.
14. **Hersir already knows the shapes of secrets** [V]: `redact.rs` finds GitHub's, GitLab's, Anthropic's and OpenAI's
    (`sk-`), Slack's, Atlassian's, AWS's and npm's tokens in text (`crates/gizai-agents/src/redact.rs:6-11`): a base for
    the check on what a runner sends up (T 3.6, item 4).

**What Cloud Agents touches, in short** [I]: Hersir Cloud's sign-in and devices (a new kind, a new way to join), T's
claims and run summaries (a runner's fields), a program without a window (new), the keychain (a server's store),
the run engine's start (a sandbox around each run), and app.hersir.dev (a Runners page). It doesn't touch the chat,
Memory, the editor, the terminal or the desktop's screens beyond a card's **Send to runner** and its "Runs on".
