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

## 3. The feature

### 3.0 What it should do, and the architecture

**What it should do** (the card, T 3.8 and T's phase 4): a runner on a server of the customer's own takes a workspace's
cards: it signs in and joins a workspace, gets its CLI login sealed to it, claims cards (phase 3's claims) for a member
or for a pool, runs them with its own agents in a sandbox under limits the workspace sets, and reports run summaries.
Out of scope: code and design.

**The architecture recommended** (option B, section 4) [I]:

```
 The customer's server (a Linux VPS or a spare PC)        Hersir Cloud, cloud.hersir.dev            app.hersir.dev
┌──────────────────────────────────────────────┐        ┌──────────────────────────────────┐      ┌────────────────────────┐
│ hersir-runner: a service, its own user,      │ HTTPS  │ workspaces, shared projects (T)  │ API  │ Runners: add one, its  │
│  no window                                   │  out   │ runners: join codes, tokens,     │◄─────┼─ status, Start, Pause, │
│ a copy of the workspace's shared projects   ─┼───────►│   Start and Pause, limits,       │      │   Remove, limits       │
│   (as a member's computer has, T 3.1)        │◄───────┼─  status (no secrets)            │      │ a card: Send to runner │
│ its agents, from a team template             │ Reverb │ claims (device = the runner,     │      └────────────────────────┘
│ a sealed store: CLI logins, API keys, the    │  out   │   for a member), run summaries,  │
│   git and gh logins: never leave             │        │   the audit log                  │
│ each run in a box: the worktree, a temp      │        └──────────────────────────────────┘
│   folder and the CLI; network only through   │             ▲ the same claims and summaries as members' computers
│   the runner's allowlist                     │        Ana's PC and Ben's MacBook (T phase 3): Take, Send to runner
│ run logs, sessions, the code: stay here      │
└──────────────────────────────────────────────┘
```

- **A runner is a member's computer without a desk** [I]: it keeps a copy of the shared projects it may take, as a
  member's Hersir does (T 3.1), runs the same engine, and sends the same changes and run summaries. Everything T says
  about what is shared, and what never leaves a computer, holds for it.
- **It belongs to the workspace**, not to the person who added it, so a pool keeps working when that person leaves; an
  own runner is tied to one member and goes when they go.
- **It only ever connects out**: HTTPS to cloud.hersir.dev and its Reverb socket, its git host, and its CLIs' APIs.
  Nothing connects into the customer's network, as with GitHub's and Anthropic's self-hosted runners (3.6).
- **Hersir Cloud never holds its logins or keys**, and runs no agent: the compute and the inference are the
  customer's, on the customer's accounts (`PAID-FEATURES.md:22, 88, 153-158`).

### 3.1 Question 1: how a runner signs in and joins a workspace

**Recommended: a join code made on app.hersir.dev, used once on the server, then Start on app.hersir.dev** [I; the
pattern is GitHub's, GitLab's and Buildkite's runner tokens and Tailscale's auth keys, 3.6].

1. **Add a runner** (app.hersir.dev → the workspace → Runners): an owner or admin picks a name (`build-1`) and **For
   everyone** (the pool) or **For one member** (an own runner, for themselves or, as an admin, for someone else). The
   server makes a join code, `HJ-` and 26 characters (128 random bits in base32 with a check character, as Remote's
   pairing code, P 3.13), valid one hour, used once, kept only as a hash, and audited. The page shows two lines to paste
   on the server: the install line (3.4) and `hersir-runner join HJ-…`.
2. **On the server**, `hersir-runner join HJ-…` makes the runner's id (a UUIDv7, as a computer's) and its keys, an
   Ed25519 and an X25519 pair as a computer has (P 3.2), in its state folder, and calls `POST /api/v1/runners/join` with
   the code, its name, platform, version and public keys. The server checks the code, makes the runner and answers with
   the runner's own token and its **fingerprint** (8 characters from its Ed25519 key). The runner prints: "Joined
   Yotech as build-1. Fingerprint 4F2A-9C1B. It takes no cards until it is started on app.hersir.dev."
3. **Start**: app.hersir.dev shows the runner as *Waiting to start*, with its name, the address it joined from and the
   same fingerprint. The admin compares the two and presses **Start**, with the authenticator's code (T's step-up for
   admin actions, T 3.4). So a join code that leaks gives a stranger at most a runner that waits, in plain sight.
4. **Its token**: the runner's own, scope `runner`, valid a year and renewed in its last 30 days, as a computer's
   (`PROTOCOL.md:117-134`); refused at once after **Remove**. It lives in the runner's sealed store (3.2).
5. **What its token may do**: read the shared projects of its workspace that its limits name (3.4); claim cards sent to
   it or to its pool; write only the cards it claimed (move them by their gates, comment, branch, pull request link,
   hold, run summaries); report its status. Never invite, change roles, share or unshare a project, read the audit log or
   see members' emails. In the sharing schema (T 5.2) this is one more writer, `runner`, beside the roles.
6. **Pause, Start and Remove** (an owner or admin; an own runner's member may pause and start it too): **Pause** takes
   no new cards and lets the runs at work finish; **Remove** revokes its token at once, releases its claims (its runs
   end), sends `runner.removed`, and the runner wipes its copy of the board, keeping only its worktrees on the
   customer's disk (as T 3.4's removal of a member). Every one of them goes in the audit log.

**Why a join code and not the desktop's sign-in** [V the sign-in, I the reasons]: the desktop's sign-in needs a
browser on the same computer (2.3, item 3), and gives a token to a *person's* device. A server has no browser, and a
pool must outlive the person who set it up. **The other way** is the device authorization grant (RFC 8628), which
Passport 13.12 ships and Hersir Cloud turned off (`AppServiceProvider.php:31-33`): `hersir-runner join` would print a
short code and a link, and an admin would approve it in their browser with their password and authenticator. It needs
no copying of a code onto the server, but the token it gives is a person's, it is open to "approve this code" phishing,
and it needs a second step to attach the runner to a workspace. D2 (section 11) puts the two to Jefsev.

**Where the runner lives on the server** [I]: as a systemd service, `hersir-runner.service`, under a user of its own
(`hersir-runner`, no sudo, no password), its state in `/var/lib/hersir-runner` (its database, worktrees, logs and sealed
store) and its settings in `/etc/hersir-runner/runner.toml`, which only root can change (3.4).

### 3.2 Question 2: its CLI login, sealed to it, and what never leaves it

**What the vendors allow** [V, read 2026-12-18, section 10]:

- **Claude Code** signs in on a server in three ways. `claude setup-token` makes "a one-year OAuth token" for "CI
  pipelines, scripts, or other environments where interactive browser login isn't available"; it "does not save the
  token anywhere; copy it and set it as the `CLAUDE_CODE_OAUTH_TOKEN` environment variable", and "requires a Pro, Max,
  Ultra, Team, or Enterprise plan". `claude auth login` works over SSH by copying its link into a browser elsewhere and
  pasting the code back; on Linux the login is kept in `~/.claude/.credentials.json` with mode `0600`, and "Using Claude
  Code doesn't extend the login". `ANTHROPIC_API_KEY` (a Console key), and Amazon Bedrock, Google Cloud's Agent Platform
  and Microsoft Foundry, through their own variables. With several set, a cloud provider wins, then
  `ANTHROPIC_AUTH_TOKEN`, then `ANTHROPIC_API_KEY`, then `apiKeyHelper`, then `CLAUDE_CODE_OAUTH_TOKEN`, then the stored
  login (code.claude.com, *Authentication*).
- **Anthropic's rules**: "developers may not collect, store, or intermediate Claude.ai credentials or session tokens —
  sign-in to a Claude account must complete through Anthropic's own flow"; "Each end user must authenticate with their
  own Anthropic API key, Claude subscription plan credentials, or 3P inference provider credential"; and the page "does
  not restrict how customers provision and manage their own API keys … for example, configuring an API key in a
  development environment, secrets manager, or machine image for use by the customer's own authorized users — provided
  the resulting usage is billed to the key owner". Products that run Claude Code "in hosted sandboxes or other agent
  infrastructure" must accept the Commercial Terms, keep the binary unmodified and keep every sign-in method
  (code.claude.com, *Legal and compliance*). The Consumer Terms: "You may not share your Account login information … or
  make your Account available to anyone else." A Team plan: "Each seat is for one named individual." And Claude Code's
  own GitHub Actions page: "For a secret shared across repositories, authenticate with an API key … since an OAuth
  token is tied to the subscription of the person who ran `claude setup-token`."
- **Codex**: `codex login --with-api-key`, `codex login --device-auth` (a device code, beta, which the account or the
  workspace's admin must turn on), and for ChatGPT Enterprise an access token "intended for trusted scripts, schedulers,
  and private CI runners"; logins in `$CODEX_HOME/auth.json`, to be treated "like a password". OpenAI: "The right way to
  authenticate automation is with an API key"; a ChatGPT login on a runner only when "you specifically need to run the
  workflow as your Codex account", never "for public or open-source repositories", and "Use one `auth.json` per runner"
  (learn.chatgpt.com, *Authentication* and *CI/CD*).
- **Antigravity** (which replaced the Gemini CLI on 18 June 2026): `agy login --no-browser` prints a link and takes a
  code back; it keeps its session in the OS keyring, so on a server it needs one (antigravity.google, *Install*).

**So, which login a runner may use** [I, on those rules]:

| Runner | Its login | Why |
|---|---|---|
| **An own runner** (one member's cards) | that member's own: their subscription (`claude setup-token` or `claude auth login`, `codex login --device-auth`), or their own API key | it is that person's own use of their own account, on their own server, through the vendor's own sign-in; Anthropic allows the unmodified binary "where a platform hosts Claude Code" |
| **A pool** (anyone's cards) | only the company's own API key (Anthropic Console, OpenAI) or cloud provider (Bedrock, Agent Platform, Foundry), billed to the company | one person's subscription serving other people's cards "makes the account available to anyone else", and a Team seat "is for one named individual"; the API-key paragraph above allows exactly this |
| A pool, later, with members' own logins | each member's own `setup-token` in a folder of its own (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`), and each card run under the login of the member it runs for | allowed by the same rules, but every member must set it up on the server; Anthropic's own self-hosted runners lock to one owner for the same reason (3.6). Not in v1 (D4) |

The runner enforces the rule: a pool refuses to start with a subscription login (it reads which kind it holds: an
API key or a provider's variables, or not), and says so on app.hersir.dev: "build-1 is for everyone, so it needs your
company's API key, not one person's Claude plan."

**How the login gets onto the runner, sealed to it** [I]:

1. **Through the vendor's own sign-in, on the runner itself** (the only way for a subscription login, and the
   default): over SSH, `hersir-runner login claude` runs `claude setup-token` as the runner's user, the person opens its
   link on their own computer and pastes the code back, and the runner keeps the token it prints in its sealed store;
   `hersir-runner login codex` runs `codex login --device-auth` with the runner's own `CODEX_HOME`. Hersir only starts
   the vendor's command; the sign-in completes "through Anthropic's own flow", and nothing goes through Hersir Cloud.
2. **An API key typed on the runner**: `hersir-runner key set anthropic` reads it from standard input (never an
   argument, so it is never in the shell's history or the process list) into the sealed store.
3. **An API key sent from app.hersir.dev, sealed to the runner** (a convenience, not in v1, D5): the admin's browser
   seals it to the runner's X25519 key (the one shown with the fingerprint at Start), with XChaCha20-Poly1305, the cipher
   Hersir already uses (P 3.2); the server keeps the ciphertext at most 10 minutes, until the runner fetches it, then
   deletes it. Never for a subscription token: that would be Hersir collecting and passing on "Claude.ai credentials or
   session tokens".

**Sealed at rest**: the runner's store is one file in its state folder, encrypted with a key that only the runner's
service gets from systemd at start, bound to the machine's TPM2 when it has one (3.4 has systemd's own words for it).
A copy of the disk, or a backup of the folder, doesn't open on another machine. Where systemd can't do that (a
container), it is a file of mode `0600` owned by the runner's user, and the runner's status says so.

**How a run gets it** [V the mechanism, I the rest]: only in the environment of the CLI it starts, under the names
that CLI signs in with, which Hersir already keeps for that CLI alone (`run_env.rs:31-46`, 2.3 item 6); never in a
file in the worktree, never in a log (the run's log goes through the same shapes as `redact.rs`). In a sandboxed run
(3.4), an API key doesn't go into the box at all: the CLI talks to a small proxy of the runner's, outside the box, which
adds the key to each request to the vendor, as Anthropic's own guide for hosting agents recommends ("run a proxy
outside the agent's security boundary that injects credentials into outgoing requests"). A subscription token can't be
used that way without Hersir standing in the middle of Anthropic's sign-in, so on an own runner it goes into the box as
the variable, which is the same exposure it has on that member's desktop today [I].

**Expiry**: a `setup-token` lasts a year, a stored Claude login ends on its own date, and Codex refreshes its own
every few days. The runner checks each login once a day (`claude auth status`, `codex login status`) and reports only
*signed in, until when*, never the account's email. Thirty days before a login ends, app.hersir.dev says so to the
runner's admins and its member; a run that fails because the CLI isn't logged in (`runs.rs:1982`) holds the *runner*
for that CLI, not the card: "build-1's Claude Code sign-in ended. Sign in again on build-1: `hersir-runner login
claude`."

**Git and GitHub on the runner** [I]: pushing needs a key with write access to each repository: `hersir-runner repo
add <url>` makes a deploy key on the runner and prints its public half to add in the repository's settings. Opening
pull requests needs gh's login: a fine-grained token limited to those repositories (contents and pull requests), typed
on the runner (`gh auth login --with-token` as the runner's user). Agents never get either: the box doesn't mount the
runner's `~/.ssh` or gh's folder, the run's environment drops every `_TOKEN` (2.3 item 6), and Hersir pushes the branch
and opens the pull request itself after the run, as it does today (2.3 item 10).

**What never leaves the runner** [I, on T 3.2 and 3.6]:

| Never leaves | Where it is |
|---|---|
| CLI logins, API keys, the providers' credentials | the sealed store; in a run only as a variable or behind the proxy |
| The deploy keys and gh's login | the runner user's `~/.ssh` and gh's folder, outside every box |
| The runner's own private keys and token | the sealed store |
| The code: clones, worktrees, branches until pushed | `/var/lib/hersir-runner` (pushes go to the team's own git host, as today) |
| Run logs, tool calls, diffs, prompts, CLI sessions | the runner, kept 14 days (`hersir-runner log HT-12`) |
| Its agents' instructions and settings | the runner's database, from a team template file (2.3 item 13) |
| Its projects' setup, install and preview commands, its network allowlist | `runner.toml` |

**What leaves it, as from any member's computer**: the board rows it writes (moves by gates, comments, branch, pull
request link, holds) after the secret check, run summaries (3.3), and its status: name, platform, version, online, the
runs at work (card, agent, for whom, since when), free places, and per CLI its name, version and *signed in until*.

### 3.3 Question 3: claiming cards for a member or a pool, and reporting

**How a card gets to a runner** [I]:

- **Send to runner** (a member and up, on a card in Hersir or on app.hersir.dev): **build-1**, or **The pool**. It sets
  a new shared field of the card, `runs_on` (`{ runner_id | "pool", by_member_id, at }`), and the audit log says "Ana
  sent HT-12 to build-1". The member it runs **for** is the one who sent it.
- **Take on build-1**: on a card, a member with an own runner sees it beside **Take** (which runs on this computer, T
  phase 3). It is Send to runner for their own runner.
- **A column that goes to the pool** (phase R3, an owner or admin, per shared project): "Cards here run on the pool".
  A card moved into it gets `runs_on: pool`, for the member who moved it, or for its assignee when an agent moved it.
- A runner never takes a card that a member took on their own computer, and a member's Take of a card sent to a runner
  is refused until it is taken back (`sendToRunner(taskId, null)`).

**The claim** (T 3.3's, with one more field) [I]: before the run, the runner calls `POST /workspaces/{ws}/claims` with
`{ task_id, run_id, device_id, for_member_id }`. The server checks, in one transaction: the card's `runs_on` names this
runner, or the pool and this runner is in it; the runner is started; the card's project and column are in its limits
(3.4); `for_member_id` is the member who sent it, still a member and up; today's spend is under the runner's daily cap;
nobody else holds the claim. Then a lease of 30 minutes, renewed every 5 minutes while the run lives, released when it
ends (T 3.3). A second runner gets `409 claimed`.

**For a pool, the server picks** [I]: rather than every free runner racing for every card, a pool runner asks
`POST /workspaces/{ws}/runners/me/next` when it has a free place (and when Reverb rings `ws.changed`); the server gives
it the oldest card waiting for the pool that this runner's agents and limits can take, already claimed, or `204`. One
query, no races, and the server can be fair between members later. An own runner uses the plain claim.

**Which of its agents runs it** [V the mechanism, I the rest]: the runner's agents work the columns as a member's
computer's do (`column_agents` on its own copy, T 3.2), from the team template it imported. Its status tells the
server which roles it has per column, so `next` gives it only cards it can run.

**How the run goes**: as on any Hersir (2.3 item 1): a worktree from its own clone of the shared project's repository
(link and main branch are shared rows, T 3.8), the card's prompt, the agent's instructions, its limits, the push at the
end and the pull request after QA, and the card moved by its gates. Its writes go through the outbox like a member's
computer's (T 3.1), sent with the runner's token, checked against the `runner` writer, and shown as "Frontend agent on
build-1 for Ana" (Paperclip's responsible user, T 3.9).

**When its CLI asks** [V the rule, I its use]: nobody watches a runner, so a permission question gets Deny at once,
as for a board check today (`asks.rs:6-7, 32`), and the run goes on without it; its summary lists what was denied
(`asks::unwatched_note`). A run that can't go on ends with `needs_decision`, and the card waits for the member it ran
for, in gold: "build-1 needs you on HT-12". Their answer (a comment and **Continue on build-1**) sends it back to the
same runner, which continues the run's own session. Commands a run asks someone to run (`run_for_me`, such as a
system package) go to the runner's admins as "Run this on build-1", since only they can reach the server.

**Stop**: the member it runs for, an owner or an admin presses **Stop** on the card; the server ends the claim and rings
`claim.changed { task_id, stopped: true }`; the runner ends the run's process tree (`Tree::end`, `AGENTS.md`) and
reports it as stopped.

**What it reports** (T 3.2's run summary, the same shape from every computer, plus four fields):

| Field | From a member's computer | From a runner |
|---|---|---|
| Agent's name and role, CLI and model, start and end, status and outcome, the summary of its result line, branch, pull request link, last commit | ✓ | ✓ |
| The computer's name, the member | "Ana's PC", Ana | "build-1", **for** Ana |
| Minutes and tool calls | ✓ (new for both) | ✓ |
| Cost in dollars, when the CLI reports one | ✓ (new for both) | ✓; what the daily cap counts |
| What its CLI was denied | — | ✓ |

**What stays on the runner**: the log, tool calls and answers, the diff, screenshots, prompts and the session, 14 days
(T9 a). A member who needs more reads the pull request, or asks the runner's admin. Streaming a run's log end to end
to the member it runs for is a later step (D8).

**Its status, for people** [I]: app.hersir.dev's Runners page shows each runner online or not, Started, Paused or
Waiting to start, its runs at work (a teal dot only while an agent runs), its free places, its CLIs and until when they
are signed in, its version and when it was last seen. The status comes over Reverb's presence and one call when it
changes, and the server keeps it in its cache, not in SQLite (3.5).
