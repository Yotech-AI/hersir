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

1. **A runner** (`hersir-runner`, no window) on a Linux server of the customer's own is the workspace's (a pool, or one
   member's); it joins with a one-time code from app.hersir.dev, waits for an admin's Start, and only connects out (3.1).
2. **Its CLI login is made on the runner** through the vendor's own sign-in, in a store sealed to that machine; Hersir
   Cloud never sees it. An own runner may use its member's plan; a pool only the company's API key (3.2).
3. **It claims cards sent to it** for the member who sent them (T's claim plus `for_member_id`), denies its CLI's
   questions at once, and reports T's run summary plus minutes, cost and what was denied; logs stay on it (3.3).
4. **A box per run** with only its worktree and a network allowlist, never the repository's own CLI settings; limits
   from app.hersir.dev that the runner can only narrow (3.4). Included in Team, a runner per paid seat (3.5).
5. **Recommended: option B** in three phases (own runner, box, pools): eight cards, 34 to 45 agent-days (6, 8). The run
   engine lives in the Tauri crate and moves out first (D3); the decision that shapes the rest is D4.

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
   token named `device:<id>`, scope `cloud`, valid a year (`PROTOCOL.md:120`, `AppServiceProvider.php:100-113`).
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
   `runs.rs:24-25`), a dollar cap per Claude Code turn (`--max-budget-usd`, `kinds/mod.rs:57`), runs at once (3), memory
   for all runs and per run, and CPU and disk weights and a CPU quota, in a systemd slice on Linux
   (`crates/gizai-agents/src/run_memory.rs:1-20`), and no new start while the computer is busy (`docs/PLATFORMS.md:111`).
   A runner keeps all of them and adds a workspace's.
9. **Claims are local; Teams adds the server's** [V]: a run claims its card in the same write that makes the run, with a
   50-minute lease (`crates/gizai-core/src/runs.rs:9, 92-126`). T's phase 3 adds a claim on the server before any run of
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
   (`PROTOCOL.md:120-134`); refused at once after **Remove**. It lives in the runner's sealed store (3.2).
5. **What its token may do**: read the shared projects of its workspace that its limits name (3.4); claim cards sent to
   it or to its pool; write only the cards it claimed (move them by their gates, comment, branch, pull request link,
   hold, run summaries); report its status. Never invite, change roles, share or unshare a project, read the audit log or
   see members' emails. In the sharing schema (T 5.2) this is one more writer, `runner`, beside the roles.
6. **Pause, Start and Remove** (an owner or admin; an own runner's member too): **Pause** takes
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

**Sealed at rest** [V systemd's words, read 2026-12-18; I the design]: the runner's store is one file in its state
folder, encrypted (XChaCha20-Poly1305) with a random store key. The install makes that key once and seals it with
`systemd-creds encrypt`, whose default "auto" uses the TPM2 "if a TPM2 device is found and not running in a
container", and the host's own key (`/var/lib/systemd/credential.secret`, "only accessible to the root user") when
`/var/lib/systemd/` is on persistent media; a TPM2-sealed credential "can only be decrypted again by the local
machine". The unit loads it with `LoadCredentialEncrypted=` (systemd 247 and later): systemd decrypts it at start and
puts it in `$CREDENTIALS_DIRECTORY`, "placed in unswappable memory" and "only accessible to the UID associated with the
unit … (and the superuser)". So the runner's own user can't read its store without the running service, and a copy of
the disk or of the folder doesn't open elsewhere. `hersir-runner key set` and `login` hand what they get to the running
service over its own socket, which writes the store. systemd itself warns that "environment variables are not suitable
for passing secrets … to service processes": the store key never is one. Where systemd can't do this (a container, a
system without systemd), the store key is a file of mode `0600` owned by the runner's user, and the runner's status
says "sealed by file only".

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
(3.4, from phase R3); `for_member_id` is the member who sent it, still a member and up; today's spend is under the
runner's daily cap (from R3); nobody else holds the claim. Then a lease of 30 minutes, renewed every 5 minutes while the run lives, released when it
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

### 3.4 Question 4: what it may run, its sandbox, and the limits a workspace sets

**What is at stake** [I, on V sources]: a runner holds all three legs of what Simon Willison calls the lethal
trifecta, "Access to your private data", "Exposure to untrusted content" and "The ability to externally communicate in
a way that could be used to steal your data": the code and keys of every project it takes, cards and comments written
by other people (and pages its agents read), and git push and the network. OWASP says of prompt injection that "it is
unclear if there are fool-proof methods of prevention". Anthropic's own runners carry the same warning: "A self-hosted
runner executes arbitrary, model-directed code on your infrastructure on behalf of everyone who can dispatch a session
to its environment." So the design doesn't rely on the agent behaving: it limits what a run can reach.

**What Hersir never runs because of the board** [V the code, I the rule]:

1. **A shared project's setup, install and preview commands** never travel (T 3.6, item 3): a runner's admin sets them
   per project in `runner.toml`, or the runner runs none. No member can make a runner run a command by editing a field.
2. **A repository's own CLI settings.** Today a card's Claude Code run loads "yours, the project's shared ones and its
   local ones" (`--setting-sources user,project,local`, `crates/gizai-agents/src/claude.rs:9, 64, 138`), with the hooks
   and MCP servers they bring. On a runner any member could commit a `.claude/settings.json` with a hook, and Claude
   Code's hooks "run outside the sandbox". So a runner loads only its own settings (`--setting-sources user`, with its
   own `CLAUDE_CONFIG_DIR`), as Anthropic's runners do with `--trust-workspace false`, which ignores the repository's
   "`permissions.allow`, hooks and access-granting `sandbox.*` keys" [V]. The same for Codex's and the ACP CLIs'
   project settings [I].
3. **Only what its agents do from a card's text**, inside the box below.

**The sandbox, in layers** [V the quotes, I the design]:

| Layer | What it does | Quotes |
|---|---|---|
| 1. The machine | a server or VM used only for runners, never a developer's own computer with their keys | Anthropic: "Run the runner as a dedicated user or in a container, never as your own user." GitHub: self-hosted runners "can be persistently compromised by untrusted code" |
| 2. The service | `hersir-runner.service` under its own user, with systemd's hardening: `ProtectSystem=strict` ("the entire file system hierarchy is mounted read-only" except its state folder), `ProtectHome=` ("/home/, /root, and /run/user are made inaccessible and empty"), `PrivateTmp=`, `MemoryMax=`, `CPUQuota=`, `TasksMax=` | `systemd.exec` and `systemd.resource-control` (freedesktop.org) |
| 3. Each run in a box | a rootless Podman container per run, removed when the run ends: only the worktree, the parts of the git folder a commit writes (as Codex's writable roots today, `kinds/codex.rs:84-105`), the run's temp folder and the CLI's program (read only) are mounted; no `~/.ssh`, no gh folder, no other worktree, no runner state; all capabilities dropped, `no-new-privileges`, a non-root user, and the run's own memory, CPU and process limits | Anthropic's secure deployment: "Mount only needed directories, prefer read-only", "Drop Linux capabilities in containers"; Podman rootless is Apache-2.0 and needs `newuidmap`, `newgidmap` and subordinate ids |
| 4. The network | the box has no network of its own but the runner's proxy, which lets through only the hosts on the allowlist (the CLI's API, the git host, the package registries a project names) and never the cloud's metadata address `169.254.169.254`; the proxy adds an API key to the vendor's requests (3.2) | Anthropic: "Restrict to specific endpoints via proxy"; "block all egress except to your proxy". systemd's `IPAddressDeny=` filters addresses, not host names, so a host allowlist needs the proxy |
| 5. Inside the box | the CLI in its most open mode: the box is the boundary, and nobody can answer its questions (D6) | Codex: "If the container is your intended security boundary, run Codex with `--sandbox danger-full-access`". Claude Code: "Bash sandboxing isn't a security boundary … To limit what Claude Code itself can reach, run it in a container or virtual machine." Its skip-permissions mode "refuses to start … when running as root", so the box runs as a plain user |

- **Stronger boxes** where the customer wants them: gVisor (`runsc`, Apache-2.0) as Podman's runtime, which works
  inside a VPS without KVM ("a better choice when running inside a VM"), at the cost of "reduced application
  compatibility and higher per-system call overhead"; Firecracker or Kata (Apache-2.0) need `/dev/kvm`, which many
  VPSes don't have [V the quotes, I the advice]. A setting in `runner.toml`, not the default.
- **An own runner before the boxes exist** (phase R1, section 6) runs as its member's desktop runs today, under the
  runner's own user: Claude Code with its own sandbox on and required (`sandbox.enabled`, `failIfUnavailable: true`,
  `allowUnsandboxedCommands: false`; bubblewrap and socat on Linux), Codex in `workspace-write` (its bwrap and seccomp
  sandbox), `acceptEdits`, and Deny at once for every question. That is the trust its member already gives their own
  computer, and the docs say so plainly: it is not a boundary against a hostile card. **A pool never runs without the
  box** [I].
- **What the box doesn't fix** [V Anthropic's gaps, I]: "Within your proxy's allowlist, the agent can send data to any
  allowed domain", and the proxy sees host names, not paths ("No TLS inspection"). The box holds no git or registry
  login, and Hersir pushes after the run, outside the box, so the git host and the registries serve it only to fetch;
  any allowed host that takes writes without a login is a way out, so the list stays short. A kernel bug could let a
  run out of a container, and the runner's own logins are on the same machine. Hence layer 1, and a VM per runner for
  the cautious.

**The limits a workspace sets** [I]: on app.hersir.dev, per runner (and a default for the pool), by an owner or admin;
enforced by the server when it hands out a claim, and by the runner when it runs. The runner's own `runner.toml` can
only **narrow** them, never widen them: the server can't make a runner take a project, a column or a host its admin
didn't allow, as Buildkite's agents enforce `--allowed-repositories` and `--no-command-eval` locally [V Buildkite].
The server's side comes in phase R3 (HC-f). Before it, in R1, an own runner takes only its member's cards, in the
shared projects its `runner.toml` names and its member can work on, and the runner enforces the defaults below
itself; the server checks only that the card was sent to this runner, by its member.

| Limit | Default | Enforced by |
|---|---|---|
| Which shared projects it takes | none, until an admin picks them | the server (claims, `next`) and the runner |
| Which columns, so which roles | the columns its agents work | the server (`next`) and the runner |
| Who may send cards to it | members and up; an own runner, its member only | the server |
| Runs at once | 2 | the runner; the server counts its claims |
| Minutes and tool calls per run | Hersir's own, 90 and 200 (`runs.rs:24-25`) | the runner |
| Dollars per run | $5 (Claude Code's `--max-budget-usd`, 2.3 item 8) | the runner |
| Dollars a day, for the runner | $50, counted from its run summaries' costs | the server stops handing out claims; the runner stops starting runs |
| Memory, CPU and processes per run | 4 GB, 2 CPUs, 1,024 processes | the runner (the box, or its systemd slice, 2.3 item 8) |
| Hosts its runs may reach | the CLI's API, the git host (to fetch: the box has no git login), npm, PyPI, crates.io | the runner's proxy (`runner.toml` only: the server never sends hosts) |
| How long it keeps run logs | 14 days | the runner |

**Installing it** [I]: Linux first, x86_64 and arm64, as a signed release's ready-made build (the release's own
signature, as the app's, `docs/RELEASING.md`), with the systemd unit and a one-line install that checks the signature
as hersir.dev's does (`docs/PLATFORMS.md:10, 117`). It needs git, ssh, and for boxes Podman with subordinate ids; it
needs no WebKit, display or desktop keychain once the engine lives outside the Tauri crate (section 4, D3). The CLIs
are installed by their vendors' own installers, on the runner, by the customer: Hersir's release doesn't ship them.
A runner on macOS (a Mac mini in an office) could come later with the CLIs' own sandboxes (Seatbelt); Windows isn't
planned (D7).

### 3.5 Question 5: the plan and the price, against decision 0005's Team plan

**What runners cost Hersir Cloud** [I, on T 3.10's and P 3.15's figures]: a runner is one more device: one Reverb
socket, the change feed as a member's computer reads it, a claim and its renewal every 5 minutes per run, a status call
when something changes, and its run summaries (a few KB each). No compute, storage of code or inference: those are the
customer's.

| A month, EUR, excl. VAT | 10 workspaces, 20 runners | 100 workspaces, 200 runners | 1,000 workspaces, 2,000 runners |
|---|---|---|---|
| Sockets | 20 more | 200 more | 2,000 more: Reverb's own server (T 3.10 has it there by then) |
| Calls | a few a minute | a few a second | tens a second: status in the cache, not SQLite |
| Database | run summaries: a few MB | about 100 MB a year | about 1 GB a year |
| **Extra for Cloud Agents** | **about €0** | **about €0** | **about €10 to €20** |

**What others do** [V, 3.6]: Anthropic offers its self-hosted runners on its Team and Enterprise plans; Grok Build's
(Cursor's) pool workers need a team's service-account key: "Personal logins and other API key types can't start pool
workers".

**Options** (`PAID-FEATURES.md:53` already puts "Agent runner relay (run agents on your own server)" in Team, later,
and in Business) [I]:

- a. **Included in Team, as many runners as the workspace has paid seats** (at least 2); more on Business.
  *Recommended.* It costs Hersir Cloud nearly nothing, it is the strongest reason for a team to pay for seats, and it
  doesn't let a team skip seats: only members (paid seats) can send cards to a runner, and viewers can't.
- b. **€10 a runner a month**, priced as a seat, on top of Team: more revenue per team, one more line in Stripe, and a
  reason to put two pools' work on one big runner.
- c. **Business only**: keeps Team simple; makes Cloud Agents a sales conversation, which the roadmap's "a server of
  yours" doesn't suggest.

**Personal users** [I]: a runner takes a *workspace's* cards. One person with a server and no team has two ways: a
workspace of their own on Team (2 seats at least: about €20 a month), or later a headless *host* for Remote (P 3.11:
"A Hersir running on a server later would be one more tile in the rail"), which the same program without a window
makes possible. D7 asks whether that comes into Personal.

**A lapsed plan** [I, as T 3.10 and P7]: runners of a lapsed workspace take no new cards; their runs at work finish;
their claims, status and summaries stay readable for the 60 days of read-only, then go with the workspace's shared
projects.

### 3.6 Question 6: how others do it, and what to borrow

All read 2026-12-18 (section 10).

| | How it joins | Its credential | How it gets work | What its owner can limit on the machine | Their warning |
|---|---|---|---|---|---|
| **GitHub Actions** self-hosted runners (MIT) | `config.sh --url … --token …` with a registration token that "expires after one hour"; or a one-job JIT config | the runner's own, after registration | outbound only: "an HTTP(S) long poll that opens a connection … for 50 seconds" (GHES 3.13) | labels, groups; `--ephemeral` de-registers "after it has processed one job" | "self-hosted runners should almost never be used for public repositories" |
| **GitLab Runner** | a runner made in the UI gets a `glrt-` token, shown "for only a short period" | that token, which renews itself before it expires | outbound polling | instance, group or project scope; "locked" project runners; protected runners run only protected branches | the shell executor has "High-security risks" |
| **Buildkite agent** (MIT) | an agent token, "a long-lived credential", one per cluster | a session token "for the lifetime of the agent connection" | outbound | `--allowed-repositories`, `--no-command-eval`, `--no-local-hooks`, `--disconnect-after-job`; **signed pipelines**: "Agents then verify the signature before running the job" | — |
| **Anthropic**, Claude Code's self-hosted environments (beta, Team and Enterprise) | an environment secret, then a runner token; "polls for sessions" | "an Anthropic-issued, session-scoped OAuth token" per session | outbound HTTPS only, "Anthropic never connects into your network"; a lease that "lapses after about 60 seconds" | "locks the runner to that session's owner"; `--trust-workspace false`; `--confine-repo-settings`; `--kill-session-after-min` | "executes arbitrary, model-directed code … on behalf of everyone who can dispatch a session"; egress default-deny "at your own network boundary" |
| **Grok Build** (formerly Cursor's self-hosted cloud agents) | a worker started with a team's key | a team service-account key: "Personal logins … can't start pool workers" | "connects outbound via HTTPS"; "A pool worker process serves one agent" | labels, `repo=<owner/repo>` | "The live workspace runs as the worker's OS user" |
| **Tailscale** auth keys (a pattern, not a runner) | a one-off key "can only be used to connect a device or server one time"; expiry 1 to 90 days | the device's own | — | tags | "Be very careful with reusable keys!" |

**What to borrow** [I]:

1. **A short-lived, single-use join code swapped for the runner's own token** (GitHub, GitLab, Tailscale): 3.1. Not a
   reusable key.
2. **Outbound only**, and a lease that lapses when the runner goes quiet (GitHub, Anthropic): T's 30-minute claim with
   5-minute renewals already does it.
3. **Local limits the server can't override** (Buildkite's allowed repositories and no command eval, Anthropic's
   `--trust-workspace false`): `runner.toml` narrows, and the repository's own CLI settings aren't loaded (3.4).
4. **One owner at a time** (Anthropic's lock, Grok Build's team key): an own runner runs only its member's cards; a pool
   runs only on the company's key (3.2).
5. **A box per run, gone when it ends** (GitHub's ephemeral runners, Anthropic's "ephemeral per-session containers")
   (3.4).
6. **Later, signed work** (Buildkite's signed pipelines): a member's Hersir signs the card it sends, and the runner
   checks the signature against the workspace's member keys, so even a changed server couldn't hand a runner a card no
   member sent. It needs members' keys on the server and a check of them, which T doesn't have yet: section 7, risk 4.

**What Anthropic's own runners mean for Hersir** [I]: a Team or Enterprise customer of Anthropic can already run Claude
Code's cloud sessions on their own machines. Hersir's runner is different in what it takes (a board's cards in a
workflow with columns, QA and Coordinators, not chat sessions), which CLIs it runs (Claude Code, Codex, ACP CLIs), and
whose plan it needs (any Claude plan for an own runner, any API key for a pool). But it means Anthropic may grow into
this space, and that Hersir's runner should stay a thin layer around the vendors' own CLIs (section 7, risk 9).

## 4. Options

Three ways to build Cloud Agents [I; sizes in agent-days, HT and HC together, after T's phases 1 to 3].

| | A. The desktop Hersir on a server, as one more computer of a member | **B. A runner without a window, joined to the workspace** (recommended) | C. Runners hosted by Hersir Cloud |
|---|---|---|---|
| What it is | the usual Hersir, started with `--background` in a headless compositor (as `scripts/ui-test.sh` uses `cage`), signed in as a member; it holds that member's copy and takes the cards they take on it; they manage it through Remote | `hersir-runner`: the run engine without Tauri, as a systemd service; joined by a join code; the workspace's own device; own runners and pools; a box per run; the workspace's limits (3.1 to 3.4) | Hersir Cloud runs a sandbox per card (as E2B sells them) with the customer's API key passed in; nothing to install |
| Signing in | the desktop's, which needs a browser on that machine | a join code, then its own token | the customer's account |
| Its CLI login | the member's own, on the server | an own runner: its member's; a pool: the company's key (3.2) | the company's key, kept by Hersir |
| Pools | no: it is a person's computer | yes | yes |
| Its CLI's questions | to the member's chat, through Remote: they can answer | denied at once; the run ends `needs_decision` when stuck | denied at once |
| Sandbox | as on a desktop | a box per run and a proxy (3.4) | Hersir's |
| On the server | WebKitGTK, GTK, a compositor, D-Bus and a Secret Service: a desktop | git, ssh, Podman | nothing |
| "A server of yours" (the roadmap) | yes | yes | no: `PAID-FEATURES.md:158` says hosted sandboxes are "not planned" |
| Vendor terms | as the desktop | 3.2 | Anthropic's "hosted sandboxes or other agent infrastructure", the Commercial Terms, and every customer's key on Hersir's servers |
| Risks | a desktop on a server; a person's account; no pool; Remote's host-only list keeps setting it up off the device | moving the engine out of the Tauri crate (busy files); Podman on customers' servers | breaches, cost and liability on Hersir; against the roadmap |
| Size | about 4 to 6 | **about 35 to 45** (section 8) | 60 or more, and a running cost |

**Recommended: B.** It is the only option with pools, a sandbox fit for cards other people wrote, and nothing of a
desktop on a server; it keeps the vendors' rules (logins made on the runner, pools on company keys) and Hersir's own
(no inference sold, no customer's key on Hersir's servers). **A** works already once T's phase 3 is built, for one
person who keeps a spare PC with a screen at home: that is Remote and Teams, not Cloud Agents, and section 6 lets the
docs say so. **C** contradicts "a server of yours" and makes Hersir responsible for running strangers' code with their
keys.

## 5. The design (option B)

### 5.1 The screens

They use the existing components and tokens (`design/tokens.json`), in app.hersir.dev's shell from T's HT-a and HT-b:
a status shown by colour gets its dot, teal `--live` only for an agent working now, gold `--needs` only where someone
is needed. Plain words, sentence case. The names are fictional.

**On app.hersir.dev** (workspace → Runners; owners and admins manage, every member sees):

```
 Runners                                                                    [Add a runner]
 ● build-1   For everyone   Started             2 of 2 at work ●   Claude Code: API key          0.33.0
 ● ana-box   For Ana        Paused              0 of 1             Claude Code: until 3 Dec 2027  0.33.0
 ○ build-2   For everyone   Waiting to start    joined from 203.0.113.7 · 4F2A-9C1B                [Start]

 Add a runner
 Name           [build-1              ]
 Takes cards    (•) For everyone   ( ) For one member [Ana ▾]
                For everyone needs your company's API key, not one person's Claude or ChatGPT plan.
                                                                        [Cancel]  [Make a join code]

 On your server, as root:
   curl -fsSL https://hersir.dev/runner.sh | sh       installs Hersir's runner and checks its signature
   hersir-runner join HJ-7K2Q-…                       works once, for an hour
 Then start it here. Its fingerprint shows on both sides.

 build-1                                                                     [Pause]  [Remove]
 Online · Linux x86_64 · Hersir 0.33.0 · fingerprint 4F2A-9C1B
 At work    HT-12 Sign-in page · Frontend for Ana · 12 min ●                            [Stop]
            HT-15 Export as CSV · Backend for Ben · 3 min ●                             [Stop]
 Sign-ins   Claude Code 2.1.400: API key · Codex 0.180: API key
 Today      7 runs · $12.40 of $50
 Limits     Projects HT, GA · 2 at once · 90 minutes and 200 tool calls a run · $5 a run · $50 a day    [Change]
```

**On a card** (the desktop's card page and app.hersir.dev's, phase R1; Send to the pool in R3):

```
 HT-12  Sign-in page                                     [Take ▾]   Take on this computer
 Assigned to Ana                                                    Take on ana-box
                                                                    Send to build-1
                                                                    Send to the pool
 Runs on build-1 for Ana · Frontend agent · 12 min ●     [Stop]

 ● build-1 needs you                                                (gold: the run ended needs_decision)
   It couldn't install libvips: denied, as nobody watches build-1 (sudo apt install libvips-dev).
   [Continue on build-1]   [Take on this computer]
```

- **A run's summary** in the card's activity reads as a member's computer's, with "on build-1 for Ana", its minutes,
  tool calls and cost.
- **The desktop has no runner settings**: runners are set up on the server and managed on app.hersir.dev, the one
  place for people (Jefsev, 18 December, T 0). The desktop only sends cards, shows where they run, and stops them.
- **What Cloud Agents needs from other design cards** [I]: app.hersir.dev's shell and workspace sidebar (T's HT-a),
  where *Runners* is one more place; the card page on the web (T's HT-d and HT-f).

### 5.2 The data

**On Hersir Cloud** (HC migrations; T 5.2's tables are assumed built) [I]:

```
runners            (id UUID = the runner's device id, workspace_id, name, mode CHECK (pool|own),
                    for_member_id NULL,                       -- an own runner's member
                    added_by_member_id, sign_pub, box_pub, fingerprint,
                    token_hash UNIQUE, token_expires_at, platform, app_version,
                    state CHECK (waiting|started|paused), joined_ip, created_at, started_at, last_seen_at, removed_at)
runner_join_codes  (id, workspace_id, code_hash UNIQUE, name, mode, for_member_id NULL, created_by_member_id,
                    expires_at, used_at, runner_id NULL)
runner_limits      (workspace_id, runner_id NULL,             -- NULL: the pool's default
                    projects JSON, columns JSON NULL, senders JSON, runs_at_once, minutes, tool_calls,
                    usd_per_run NULL, usd_per_day NULL, updated_by_member_id, updated_at)
claims             + device_kind, + for_member_id NULL, + stop_requested_at NULL      -- T 5.2's table
```

- **A runner is not an account's device**: it is the workspace's, with a token of its own (a hash kept, as T keeps
  invites). HC's `devices` table needs an account (`user_id`, 2.3 item 4), and a pool must outlive the member who added
  it [I]. A `runner` middleware checks its token, as `device` checks a computer's, and `routes/channels.php` lets it
  join `private-workspace.<ws>` and its own `private-runner.<id>`.
- **Its status** (runs at work, free places, CLIs and their sign-ins, its roles per column) is kept in Laravel's cache
  with a 5-minute life, written when it changes and when the runner connects, and read by the Runners page; online
  comes from Reverb's presence. Not in SQLite (3.5).
- **The sharing schema** (T 5.2) gets: the card's `runs_on` (`{ runner_id: string | "pool", by_member_id, at }` or
  null), which members and up write and the runner never does; run summaries' `runner_id`, `for_member_id`, `minutes`,
  `tool_calls`, `cost_usd_micros` and `denied` (a list of short strings); and the writer `runner`, which may write only
  the cards it holds a claim on: their column by gates, comments, `branch`, `pr_url`, `hold` and its reason, and run
  summaries.
- **The audit log** (T 3.5) gets: a join code made, a runner joined, started, paused, removed; its limits changed; a
  card sent to a runner or the pool, or taken back; a run on a runner started, stopped and ended (runner, for whom,
  agent, CLI, outcome, cost). The joining address goes in as T's IP addresses do, cleared after 30 days.

**In the app** (one migration, the next free number when HT-j is built, chained with the other cards that add one;
`SCHEMA_VERSION` goes up) [I]: the card's `runs_on` as a column of `tasks` (`runs_on_json TEXT`), and the run
summary's new fields in T's run summaries table. No column is dropped (A8).

**On the runner** [I]: a Hersir database of its own (the same schema, through the same core), with its copy of the
workspace's shared projects, its agents (from a team template), its runs and their logs; `runner.toml` (root's: its
projects' commands, its narrower limits, its hosts, its box's image and runtime); and the sealed store (3.2).

### 5.3 Contracts

**Hersir Cloud's API** (`https://cloud.hersir.dev/api/v1`, PROTOCOL.md's error form `{ error, message }`) [I]. † needs
`code`, the authenticator's code, as T's admin calls.

| Call | Who | Body → answer | Phase |
|---|---|---|---|
| `POST /workspaces/{ws}/runners/join-codes` † | owner, admin | `{ name, mode: "pool" \| "own", for_member_id?, code }` → `{ join_code, expires_at }` | R1 |
| `POST /runners/join` | anyone with a join code (no token) | `{ join_code, runner_id, name, platform, app_version, sign_pub, box_pub }` → `201 { runner: { id, name, mode, for_member_id, workspace: { id, name } }, runner_token, expires_at, fingerprint }` | R1 |
| `POST /runners/me/token` | the runner | `{}` → `{ runner_token, expires_at }` (the old one revoked) | R1 |
| `PUT /runners/me/status` | the runner | `{ app_version, free_places, runs: [{ task_id, run_id, agent, role, for_member_id, started_at }], clis: [{ name, kind, version, login: "api_key" \| "provider" \| "subscription" \| "none", signed_in_until }], roles: { <column_id>: [<role>] } }` → `{ state, limits }` | R1 |
| `GET /workspaces/{ws}/runners` | every role | → `[{ id, name, mode, for_member_id, state, online, platform, app_version, fingerprint, joined_ip?, last_seen_at, status, limits, spent_today_usd }]` (`joined_ip` for owners and admins only) | R1 |
| `POST /workspaces/{ws}/runners/{id}/start` † | owner, admin; an own runner's member | `{ code }` → the runner | R1 |
| `POST /workspaces/{ws}/runners/{id}/pause` | owner, admin; an own runner's member | `{}` → the runner | R1 |
| `DELETE /workspaces/{ws}/runners/{id}` † | owner, admin; an own runner's member | `{ code }` → `204` | R1 |
| `POST /workspaces/{ws}/claims` | a member's computer (T), or a runner | `{ task_id, run_id, device_id, for_member_id? }` (`for_member_id` required from a runner) → `{ expires_at }`; `409 claimed`, `403 not_sent`; from R3 also `403 outside_limits`, `402 spent_today` | R1 |
| `DELETE /workspaces/{ws}/claims/{task_id}` | the claim's computer; also the member it runs for, an owner or an admin (`{ stop: true }`) | → `204`; rings `claim.changed { task_id, stopped }` | R1 |
| `PUT /workspaces/{ws}/runners/{id}/limits` † | owner, admin | `{ projects, columns, senders, runs_at_once, minutes, tool_calls, usd_per_run, usd_per_day, code }` → the limits | R3 |
| `POST /workspaces/{ws}/runners/me/next` | a pool's runner | `{ run_id }` → `200 { task_id, for_member_id, expires_at }` (claimed) or `204` | R3 |

New errors: `401 code_invalid` ("This join code is wrong, used or older than an hour. Make a new one on
app.hersir.dev."), `401 runner_removed`, `403 runner_waiting` ("build-2 waits to be started on app.hersir.dev."),
`403 not_sent`, `403 outside_limits`, `402 spent_today` ("build-1 has spent its $50 for today."), `422
pool_needs_api_key` (a pool's status reports a subscription login).

**Reverb** [I]: on `private-workspace.<ws>` (T 5.3), which a started runner may join: `ws.changed`, `claim.changed {
task_id, stopped? }`, `runners.changed {}`. On `private-runner.<id>`: `runner.started`, `runner.paused`,
`runner.removed`, `limits.changed`.

**The app's commands** (`src/api.ts`, Tauri commands beside T's in `src-tauri/src/cloud.rs` or `workspaces.rs`, each
on `ALLOWED` or `HOST_ONLY` in `src-tauri/src/remote/dispatch.rs`; app.hersir.dev answers the same names from the API
through T's cloud adapter) [I]:

```ts
type RunnerMode = "pool" | "own";
type RunnerState = "waiting" | "started" | "paused";
type RunnerLogin = "api_key" | "provider" | "subscription" | "none";
type RunnerCli = { name: string; kind: string; version: string; login: RunnerLogin; signedInUntil: number | null };
type RunnerRun = { taskId: string; runId: string; agent: string; role: string; forMemberId: string; startedAt: number };
type RunnerLimits = { projects: string[]; columns: string[] | null; senders: "members" | string[]; runsAtOnce: number;
                      minutes: number; toolCalls: number; usdPerRun: number | null; usdPerDay: number | null };
type Runner = { id: string; workspaceId: string; name: string; mode: RunnerMode; forMemberId: string | null;
                state: RunnerState; online: boolean; platform: string; appVersion: string; fingerprint: string;
                lastSeenAt: number | null; freePlaces: number; runs: RunnerRun[]; clis: RunnerCli[];
                limits: RunnerLimits; spentTodayUsd: number };
type RunsOn = { runnerId: string | "pool"; byMemberId: string; at: number } | null;

runners(workspaceId: string): Promise<Runner[]>                                  // ALLOWED
sendToRunner(taskId: string, runnerId: string | "pool" | null): Promise<void>    // ALLOWED: null takes it back
stopOnRunner(taskId: string): Promise<void>                                      // ALLOWED
continueOnRunner(taskId: string, note: string | null): Promise<void>             // ALLOWED: sends it back with the note
// Task gets `runsOn: RunsOn`; a run summary gets `runnerId`, `forMemberId`, `minutes`, `toolCalls`, `costUsd`, `denied`.
// events: "runners-changed"; cards keep "rows-changed".
// app.hersir.dev only, through the API: addRunner (join code), startRunner, pauseRunner, removeRunner, setRunnerLimits.
```

**`hersir-runner` on the server** (its own words are pinned in its docs page, `docs/features/runners.md`, and its
test) [I]:

```
hersir-runner join <join code>       joins a workspace, once; prints the fingerprint
hersir-runner login claude|codex     the vendor's own sign-in, as the runner's user; keeps what it gives
hersir-runner key set <name>         an API key from standard input, into the sealed store
hersir-runner repo add <url>         clones a shared project's repository; prints the deploy key to add
hersir-runner team import <file>     its agents and columns from a team template (.hersir-team.json)
hersir-runner check                  what it needs and has: git, ssh, Podman, subordinate ids, systemd's sealing, its logins
hersir-runner status                 its state, runs at work, logins and limits
hersir-runner log <card>             a run's log, kept 14 days
hersir-runner serve                  runs; the systemd service starts this
hersir-runner leave                  leaves the workspace and wipes its copy of the board
```

### 5.4 Security and privacy

3.1 to 3.4 hold the detail [I]. In short: a join code once, for an hour, and a runner that waits for Start with its
fingerprint; its own token, revoked at once by Remove; a writer that can touch only the cards it claimed; logins made
on the runner through the vendors' own sign-in, a sealed store bound to the machine, API keys behind a proxy outside
the box; pools only on company keys; the repository's own CLI settings never loaded; a box per run with only its
worktree, and a network allowlist; limits the server enforces and the runner can only narrow; every step audited. What
Hersir Cloud learns of a runner is its name, version, address at join, status and run summaries: never a login, key,
code, log or prompt. YoTech remains the customer's processor for the board (T 3.5); a runner adds no new kind of
personal data beyond whom a run was for.

### 5.5 How it is tested

- **The server (Pest)**: every call of 5.3 with its errors and each role; a join code used twice, late or for another
  workspace; a runner that isn't started can't claim; `next` hands each card once under racing runners; limits and the
  daily cap refuse claims; Remove refuses the next call and the channel; a runner's write outside its claimed card is
  refused.
- **The engine without a window**: a test program built from the new crate runs a card with the fake CLIs
  (`crates/gizai-agents/tests/fake-claude*`, `fake-acp.cjs`) with no Tauri linked, on all three systems in CI; `cargo
  tree` of `hersir-runner` has no `tauri`, `wry` or `webkit2gtk`.
- **The runner (Rust, against the fake server of `crates/gizai-cloud-client`)**: join, status, a claim, a run, a
  summary; Deny at once; a stop; an expired login holds the runner, not the card; the sealed store opens only with its
  key (a fake credentials folder in the test, never systemd's real one); nothing in the run's environment but its CLI's
  own login; a repository's `.claude/settings.json` with a hook is not loaded.
- **The box (Linux CI, `#[cfg(target_os = "linux")]`)**: a fake CLI in a rootless Podman box can't read the runner's
  store, `~/.ssh` or another worktree, can't reach a host off the allowlist, and can reach one on it; it is gone after
  the run. Skipped with a sentence where Podman is missing; CI's Ubuntu image has it [I].
- **Two Hersirs and a runner** on one computer, each with its own data folder and fake keychain (`docs/remote.md`, *Two
  Hersirs on one computer*): Ana sends a card to the runner, Ben sees "Runs on build-1 for Ana", the summary reaches
  both.
- **The screens**: component tests from 5.3's types; Playwright on app.hersir.dev against the local server for Add a
  runner, Start, Pause, Remove and limits; `scripts/ui-test.sh` for the card's Send to runner and "Runs on".

### 5.6 What is left out

Runners hosted by Hersir; Windows runners; a pool on members' own subscription logins; keys sent from app.hersir.dev
(D5); a run's log streamed to teammates (D8); cards signed by members' keys (risk 4); a runner taking cards of several
workspaces; scaling runners up and down by the queue (GitHub's autoscaling); a runner as a headless Remote host for one
person (D7); the Chief's chat or a Coordinator on a runner (they stay on members' computers).

## 6. The phases

Each phase ends with something a team can use, and needs T's phase 3 (shared projects on members' computers and
claims on the server) [I]. One card, HT-i (the engine without a window), needs nothing of Teams and can be built first.

### Phase R1: an own runner

**At its end, a user can**: on app.hersir.dev, add a runner for one member and get its join code; on their server,
install it, join, sign in Claude Code or Codex there with the vendor's own sign-in, import a team template, add the
repositories; on app.hersir.dev, compare the fingerprint and press Start. On a card, that member picks **Take on
ana-box**: the runner claims it, its agent runs it, the card moves by its gates, and everyone sees "Runs on ana-box for
Ana" and the run's summary. Its CLI's questions are denied at once; a run that gets stuck asks Ana, in gold. No box
yet: the CLIs' own sandboxes, the same trust Ana gives her own desktop. **What it proves**: a program without a window,
joining, the sealed store, logins on a server, and claims for a member, on one person's own server, before anyone
else's card can reach it.

### Phase R2: runs in a box

**At its end**: every run on a runner happens in a rootless Podman box with only its worktree, behind the runner's
network allowlist, with an API key added outside the box. An own runner can turn it on; a pool can't run without it.
**What it proves**: that a run can't reach the runner's keys, another project's code or an unlisted host, on real
servers, before cards written by other members run there.

### Phase R3: pools and the workspace's limits

**At its end**: an owner or admin adds a runner *For everyone* (on the company's API key), sets its limits (projects,
columns, who may send, runs at once, minutes, tool calls, dollars a run and a day), and marks a column "Cards here run
on the pool". Members send cards to the pool, or move them into that column; the server hands each to one free runner;
each run is for the member who sent it. **What it proves**: Cloud Agents as the roadmap puts it: "Your agents keep
working on a server of yours, connected through Hersir Cloud."

**What the docs say about option A** [I]: someone who keeps a spare computer with a screen can already run Hersir on
it, signed in as themselves, and Take cards on it from their other devices once T's phase 3 is built (Remote and
Teams). That isn't Cloud Agents, and needs nothing from this plan.

## 7. Risks, and how to lower them

| # | Risk | How to lower it |
|---|---|---|
| 1 | **A card steers a runner's agent** (prompt injection, the lethal trifecta, 3.4) | the box with only its worktree; the network allowlist; the repository's own CLI settings not loaded; only members and up may send, and only to the runners their limits name; an own runner takes only its member's cards; the card shows who wrote and changed it, and the audit log who sent it |
| 2 | **A run reads the runner's logins** | API keys stay outside the box, behind the proxy; the store opens only in the service; the box mounts no `~/.ssh` or gh folder; a run's environment holds only its CLI's own login (2.3 item 6). A subscription token on an own runner is in its run's environment, as on its member's desktop today: the docs say so |
| 3 | **The vendors' rules change** (Anthropic changed them about five times in 2026, `docs/research/paid-offering-2026-10.md` 5.1) | logins only through the vendors' own sign-in, on the runner; Hersir never holds or passes a subscription token; pools only on company keys; accept Anthropic's Commercial Terms (D10); check the legal pages before each phase |
| 4 | **A changed or breached Hersir Cloud hands a runner a card nobody sent**, or widens its limits | `runner.toml` narrows what the server may ask (projects, hosts, commands); the box; the audit log members' Hersirs check (T 3.5). Later: cards signed with members' own keys, which the runner checks (Buildkite's signed pipelines, 3.6) |
| 5 | **A join code leaks** | an hour, once, a hash on the server; the runner waits for Start; its fingerprint and joining address on app.hersir.dev |
| 6 | **A runner's token is stolen** | it lives in the sealed store; Remove revokes it at once; it can write only the cards it claimed; renewal revokes the old one; the audit log shows where it came from |
| 7 | **Podman on customers' servers** is hard to set up (subordinate ids, `newuidmap`, user namespaces turned off, a runner inside a container) | `hersir-runner check` says what is missing, with the command for the user's distribution; a guide per distribution; R1 works without a box; gVisor as an option; systemd's hardening tested with Podman (`NoNewPrivileges=` stops the setuid `newuidmap`, so the unit leaves it to the box) [I] |
| 8 | **Moving the engine collides with busy files** (`src-tauri/src/runs.rs` is in batch 2's chain, HT-16 to HT-21) | HT-i only after those are merged, as a move with no change of behaviour, and nothing else touching `runs.rs` at the same time |
| 9 | **Anthropic's own self-hosted runners**, and Grok Build's, cover part of this | Hersir's runner takes a board's cards in a workflow with any CLI; keep it a thin layer around the vendors' own CLIs, so their next change costs little |
| 10 | **Costs run away** on a company's API key | dollars a run and a day, enforced by the runner and the server; each summary shows its cost; the Runners page shows today's spend |
| 11 | **A login expires and a pool stops** without anyone noticing | the daily check; a warning 30 days before; the runner held, not the cards, with the command to sign in again |
| 12 | **A runner goes offline mid-run** | the claim's lease lapses (T 3.3); a pool's card goes back to the pool; the run's branch stays on the runner and is pushed when it comes back |
| 13 | **Teammates can't see a runner's log** | the summary, the pull request, and `hersir-runner log` for its admins; a stream to the member it ran for later (D8) |
| 14 | **Whoever is root on the runner sees everything on it**: code, logs and, with effort, its logins | as with any CI runner: the docs say a runner's server is as trusted as the code and keys on it, and recommend a machine or VM for runners only |
| 15 | **Employees and the GDPR**: a runner's summaries say whom each run was for | as T 3.5: ids, not text, in the audit log; addresses cleared after 30 days; the workspace's DPA covers run summaries |

## 8. Proposed cards

Eight cards for three features: six for **HT** (this repository) and two for **HC** (the server). No card was made.
Sizes in agent-days [I]; about 34 to 45 in all.

**At the same time**: HT-i at any time, best once batch 2's cards on `src-tauri/src/runs.rs` are merged; HT-h and HC-e
together once T's HC-d is built; HT-j after HT-i, HC-e's contract and T's HT-e; HT-k after HT-h, beside HT-j (against
fakes); HT-l after HT-j; HC-f after HC-e, beside HT-l; HT-m last. **Files several cards change**: `src-tauri/src/runs.rs`
and `src-tauri/src/lib.rs` (HT-i, then HT-j and HT-l); `src-tauri/src/remote/dispatch.rs`, `src/api.ts`, `src/types.ts`
and their contract test (HT-j, then HT-k); a migration (HT-j), chained with the other cards that add one;
`hersir-cloud/routes/channels.php` and `PROTOCOL.md` (HC-e, then HC-f).

### Feature 1: an own runner (phase R1)

**HT-h. Design: Cloud Agents on app.hersir.dev and on a card**
- Project HT. Column: Design. Role: design. Builds on: T's HT-a (app.hersir.dev's shell and the workspace's pages).
  Size: 2 to 3.
- Builds: the screens of 5.1 in every state, with their final texts: the Runners list (waiting to start, started,
  paused, offline), Add a runner with its join lines, a runner's page (its runs, sign-ins, today's spend, limits),
  Change limits, Remove with the code; on a card: Take ▾ with Take on <own runner>, Send to <runner>, Send to the pool,
  "Runs on … for …", Stop, the gold "needs you" with Continue on <runner>, a runner's summary in the activity; the
  sentences of 5.3's errors.
- Acceptance:
  - [ ] every screen and state in dark and light, from `design/tokens.json`, with final texts
  - [ ] teal only for an agent running now, gold only for a card that needs someone; a status shown by colour also has
        its dot
  - [ ] each screen names its component and the calls or commands of 5.3 it shows

**HC-e. Runners on Hersir Cloud: join codes, the runner's token, Start, Pause, Remove, status, and claims for a member**
- Project HC. Column: To do. Role: backend. Builds on: HC-a (workspaces) and HC-d (claims). Size: 4 to 5.
- Builds: the tables `runners` and `runner_join_codes`, and the claim's new fields (5.2); the R1 calls of 5.3 with
  their errors; the `runner` middleware and token (a hash, a year, renewal); `private-runner.<id>`, and runners on
  `private-workspace.<ws>`, in `routes/channels.php`; status in the cache; the `runner` writer and the card's `runs_on`
  in the sharing schema's server side; the audit events of 5.2; PROTOCOL.md's section *Runners*.
- Acceptance:
  - [ ] every R1 call of 5.3, for each role and for a runner, in Pest tests with its errors
  - [ ] a join code works once, within an hour, for its own workspace; a runner waiting to start can't claim
  - [ ] Remove refuses the runner's next call, and its channel at the next connect, and releases its claims
  - [ ] a runner's change to a card it holds no claim on is refused

**HT-i. The engine without a window: Hersir's runs and their loops in a crate without Tauri**
- Project HT. Column: To do. Role: backend. Builds on: nothing of Teams; after batch 2's cards on
  `src-tauri/src/runs.rs` (HT-16, HT-19, HT-20, HT-21) are merged. Size: 6 to 8.
- Builds: a crate (`crates/gizai-engine`, say) with no Tauri in its tree, holding the run engine (`runs.rs` and what it
  uses: run memory and CPU, the queue, the worktree sweep, the pull request check, batches, the gates' moves), the
  minute loop, and the `AppState` both the app and a program without a window build; `src-tauri` keeps its commands
  and the window, and calls the crate (AGENTS.md: "`src-tauri/` is a thin adapter"); a test program that runs a card
  with the fake CLIs and no Tauri linked.
- Acceptance:
  - [ ] `cargo tree -p gizai-engine` names no `tauri`, `wry` or `webkit2gtk`
  - [ ] every existing test passes, changed only in the paths it imports
  - [ ] a test runs a card end to end (fake CLI, worktree, gates, push to a local remote) without Tauri, in CI on all
        three systems
  - [ ] `cargo test --workspace`, `npm test`, `npm run build` and `scripts/ui-test.sh` pass

**HT-j. `hersir-runner`: joining, sign-ins, the sealed store, and an own runner's cards**
- Project HT. Column: To do. Role: backend. Builds on: HT-i; HC-e's contract (against a fake in
  `crates/gizai-cloud-client`, as `fake.rs` does); T's HT-e (copies of shared projects, claims). Size: 7 to 9 (if it
  doesn't fit one run: joining, the store, logins, status and `check` first; claims, runs and summaries second).
- Builds: the program and its commands (5.3), Linux only (`cfg(target_os = "linux")`); the systemd unit with its
  hardening and `LoadCredentialEncrypted=`; the sealed store; logins through the vendors' own commands; repositories
  with a deploy key; agents from a team template; status; claims with `for_member_id`; runs with `--setting-sources
  user` and the runner's own config folder, the CLIs' own sandboxes required, Deny at once; run summaries with their
  new fields; the card's `runs_on` (the app's migration) and `runners`, `sendToRunner`, `stopOnRunner`,
  `continueOnRunner` on `ALLOWED`; logs kept 14 days; Linux builds of `hersir-runner` in the release and `runner.sh`;
  `docs/features/runners.md` and its pinned test.
- Acceptance:
  - [ ] against the fake server: join, Start, a card sent and claimed, run with a fake CLI, its summary sent, Stop
  - [ ] the run's environment holds its CLI's own login and no other secret; the store doesn't open without its key; a
        hook in the repository's `.claude/settings.json` doesn't run (tests)
  - [ ] a question gets Deny at once and the summary lists it; an expired login holds the runner, not the card
  - [ ] `cargo test --workspace`, `npm test`, `npm run build` pass; CI on three systems (the runner's own tests on
        Linux). A change to `.github/workflows` can't be pushed over HTTPS without the workflow scope: say so in the
        hand-over (AGENTS.md, CI)

**HT-k. Runners on screen: app.hersir.dev's Runners pages, and Send to runner on a card**
- Project HT. Column: To do (after HT-h). Role: frontend. Builds on: HT-h; HC-e's and HC-f's contracts (against a
  fake); T's HT-b and HT-f. Size: 4 to 5.
- Builds: on app.hersir.dev, the Runners list, Add a runner, a runner's page, Start, Pause, Remove, and Change limits
  (shown once the server answers HC-f's calls); on a card, in the desktop and on the web: Take ▾ with Take on and Send
  to, Send to the pool (also once HC-f answers), "Runs on", Stop, the gold "needs you" with Continue on; a runner's summary in the activity.
- Acceptance:
  - [ ] each state of HT-h's design from 5.3's types (component tests)
  - [ ] Playwright on app.hersir.dev against the local server: add, start, pause, remove; change limits once HC-f is
        built
  - [ ] `scripts/ui-test.sh` covers Send to runner and "Runs on" on the desktop's card

### Feature 2: runs in a box (phase R2)

**HT-l. Each run in a box: rootless Podman, the network allowlist and the key proxy**
- Project HT. Column: To do. Role: backend. Builds on: HT-j. Size: 5 to 7.
- Builds: a rootless Podman box per run (3.4's mounts, no capabilities, no new privileges, a plain user, the run's
  memory, CPU and process limits), removed at its end; the runner's proxy with `runner.toml`'s allowlist, the metadata
  address refused, and API keys added outside the box; the CLIs' mode inside the box as D6 decides; gVisor as an option;
  `hersir-runner check` for Podman, subordinate ids and user namespaces; the docs page.
- Acceptance:
  - [ ] a fake CLI in the box can't read the store, `~/.ssh`, gh's folder or another worktree, and can write its own
        worktree (Linux CI)
  - [ ] a host off the allowlist is refused, one on it is reached, and `169.254.169.254` is refused
  - [ ] an API key is never in the box's environment or files
  - [ ] nothing of the box is left after a run, also after Stop and after the runner crashed

### Feature 3: pools and the workspace's limits (phase R3)

**HC-f. Pools and limits on Hersir Cloud**
- Project HC. Column: To do. Role: backend. Builds on: HC-e. Size: 3 to 4.
- Builds: `runner_limits` and `PUT …/limits`; the limits and the day's dollars checked on every claim; `next` for
  pools (the oldest card waiting for the pool that this runner's roles and limits take, claimed in the same
  transaction); `422 pool_needs_api_key`; a column that goes to the pool (a field of a shared project's column);
  `limits.changed`.
- Acceptance:
  - [ ] ten runners calling `next` at once get each waiting card once (Pest)
  - [ ] a claim outside the limits, or over the day's dollars, is refused with its sentence
  - [ ] a pool runner that reports a subscription login is refused

**HT-m. Pools on the runner**
- Project HT. Column: To do. Role: backend. Builds on: HT-l, HC-f. Size: 3 to 4.
- Builds: a pool runner takes work through `next`; it doesn't start with a subscription login and says why (3.2); it
  applies the limits it gets, narrowed by `runner.toml`; it needs the box; Send to the pool and the pool's column in
  the app's commands; the docs page.
- Acceptance:
  - [ ] two pool runners against the fake server share a column's cards, and no card runs twice
  - [ ] a pool runner with only a Claude subscription login doesn't start, with 3.2's sentence
  - [ ] `runner.toml`'s narrower limit wins over the server's wider one (test)

## 9. Changes proposed to `docs/PAID-FEATURES.md` (not made)

1. **Phase 4 (lines 151-158)**: "Cloud Agents: a runner on a server of yours". A program without a window
   (`hersir-runner`), joined to a workspace with a one-time join code and started on app.hersir.dev; an own runner
   (one member's cards, on that member's own login) or a pool (anyone's cards, on the company's API key or cloud
   provider); logins made on the runner through the vendors' own sign-in, never through Hersir Cloud; a box per run;
   limits a workspace sets. About 34 to 45 agent-days, not 10 to 15.
2. **"How it fits together" (lines 67-76)**: `cloud.hersir.dev` (Laravel) for the API, sign-in and runners' claims; the
   runner connects out over HTTPS and Reverb; there is no separate relay for runners.
3. **The plans table (line 53)**: "Runners on your own servers: as many as paid seats" in Team; more in Business.
4. **P6 (line 207)**: "Never Hersir-paid inference; runners on the customer's own servers; a pool only on the
   customer's API key or cloud provider; Hersir never holds or passes a CLI's subscription login; hosted sandboxes not
   planned."
5. **Anthropic (lines 179-182)**: accept the Commercial Terms before Cloud Agents ships (D10).

## 10. Sources

**In this repository and HC's** [V]: the files and lines named in the text, on main at `1b6de552` and HC at `66fcaf7`;
the Teams research at `e9d14410` (branch `hersir/ht-131-research-hersir-cloud-teams-shared-works`); `git branch` for
where Teams stands.

**Outside sources, all read 2026-12-18** [V where the text uses them]:

- Hersir's roadmap: https://hersir.dev/roadmap (as T 3.0 read it the same day)
- Claude Code: authentication https://code.claude.com/docs/en/authentication; CLI reference
  https://code.claude.com/docs/en/cli-reference; environment variables https://code.claude.com/docs/en/env-vars;
  install troubleshooting https://code.claude.com/docs/en/troubleshoot-install; legal and compliance
  https://code.claude.com/docs/en/legal-and-compliance; GitHub Actions https://code.claude.com/docs/en/github-actions;
  third-party integrations https://code.claude.com/docs/en/third-party-integrations; sandboxing
  https://code.claude.com/docs/en/sandboxing (and its reference, setup and environments pages); self-hosted
  environments https://code.claude.com/docs/en/self-hosted-environments (and its deploy page, read to 100,000
  characters, and reference page); the Agent SDK's overview https://code.claude.com/docs/en/agent-sdk/overview, hosting
  https://code.claude.com/docs/en/agent-sdk/hosting and secure deployment
  https://code.claude.com/docs/en/agent-sdk/secure-deployment
- Anthropic: Managed Agents' self-hosted sandboxes https://platform.claude.com/docs/en/managed-agents/self-hosted-sandboxes;
  Consumer Terms https://www.anthropic.com/legal/consumer-terms; Commercial Terms
  https://www.anthropic.com/legal/commercial-terms; the Team plan
  https://support.claude.com/en/articles/9266767-what-is-the-team-plan; the Agent SDK with a Claude plan
  https://support.claude.com/en/articles/15036540-use-the-claude-agent-sdk-with-your-claude-plan; monthly API credits
  https://support.claude.com/en/articles/17154008-monthly-api-credits-for-max-ultra-and-team-plans; Claude Code with Pro
  or Max https://support.claude.com/en/articles/11145838-use-claude-code-with-your-pro-or-max-plan;
  sandbox-runtime (Apache-2.0) https://github.com/anthropics/sandbox-runtime
- OpenAI Codex (developers.openai.com/codex now redirects here): authentication https://learn.chatgpt.com/docs/auth;
  CI/CD https://learn.chatgpt.com/docs/auth/ci-cd-auth; non-interactive mode
  https://learn.chatgpt.com/docs/non-interactive-mode; sandboxing https://learn.chatgpt.com/docs/sandboxing; approvals
  and security https://learn.chatgpt.com/docs/agent-approvals-security; OpenAI's terms of use
  https://openai.com/policies/terms-of-use/; openai/codex (Apache-2.0)
- Google: Gemini CLI's authentication https://geminicli.com/docs/get-started/authentication/; the move to Antigravity
  https://developers.googleblog.com/en/an-important-update-transitioning-gemini-cli-to-antigravity-cli/; Antigravity's
  install https://antigravity.google/docs/cli/install
- GitHub Actions: https://docs.github.com/en/rest/actions/self-hosted-runners;
  https://docs.github.com/en/actions/reference/security/secure-use;
  https://docs.github.com/en/actions/reference/runners/self-hosted-runners;
  https://docs.github.com/en/actions/how-tos/manage-runners/self-hosted-runners/add-runners (and its apply-labels and
  manage-access pages);
  https://docs.github.com/en/enterprise-server@3.13/actions/concepts/runners/communicating-with-self-hosted-runners;
  actions/runner (MIT)
- GitLab: https://docs.gitlab.com/ci/runners/new_creation_workflow/, https://docs.gitlab.com/security/tokens/,
  https://docs.gitlab.com/runner/register/, https://docs.gitlab.com/ci/runners/runners_scope/,
  https://docs.gitlab.com/ci/runners/configure_runners/, https://docs.gitlab.com/runner/security/
- Buildkite: https://buildkite.com/docs/agent/v3/tokens, https://buildkite.com/docs/agent/v3/signed-pipelines,
  https://buildkite.com/docs/agent/v3/securing, https://buildkite.com/docs/agent/v3/cli-start; buildkite/agent (MIT)
- Cursor and Grok Build: https://cursor.com/blog/self-hosted-cloud-agents;
  https://docs.grok.com/build/agents-window/cloud-agent/self-hosted (and its pool page)
- Others: Devin https://docs.devin.ai/enterprise/vpc/overview; Factory https://docs.factory.com/droid-computers/byom;
  OpenHands https://docs.openhands.dev/openhands/usage/sandboxes/overview; Tailscale's auth keys
  https://tailscale.com/kb/1085/auth-keys
- Sandboxes: systemd.exec https://www.freedesktop.org/software/systemd/man/latest/systemd.exec.html; systemd's resource
  control https://www.freedesktop.org/software/systemd/man/latest/systemd.resource-control.html; systemd-creds
  https://www.freedesktop.org/software/systemd/man/latest/systemd-creds.html; systemd's credentials
  https://systemd.io/CREDENTIALS/; Docker's rootless mode https://docs.docker.com/engine/security/rootless/; Podman's
  rootless tutorial https://github.com/containers/podman/blob/main/docs/tutorials/rootless_tutorial.md (Apache-2.0);
  gVisor https://gvisor.dev/docs/ and https://gvisor.dev/docs/architecture_guide/platforms/ (Apache-2.0); Firecracker
  https://firecracker-microvm.github.io (Apache-2.0); Kata Containers https://katacontainers.io (Apache-2.0)
- Prompt injection: OWASP LLM01:2025 https://genai.owasp.org/llmrisk/llm01-prompt-injection/; Simon Willison, the lethal
  trifecta https://simonwillison.net/2025/Jun/16/the-lethal-trifecta/

**Not reached, or partly** [V]: web.archive.org (blocked), so the legal page's earlier versions couldn't be compared
(this document compares it with `docs/research/paid-offering-2026-10.md` 5.1, read 6 October: "Ultra" and "Google
Cloud's Agent Platform" are new, and the paragraph on customers' own API keys wasn't quoted then); Anthropic's usage
policy (not read); GitHub's autoscaling page (404); the current github.com pages have no words on the long poll (the
Enterprise Server 3.13 page has); some quotes from support.claude.com, anthropic.com/legal and openai.com came back
cut at about 125 characters and are quoted only as far as they went. Hersir's decision record 0005 lives in Hersir's
own data and could not be read (section 0). Nothing was run against a real CLI, server, Podman or systemd: every
statement about them is from their docs.

## 11. Decisions for Jefsev

Each with options and a recommendation.

**D1. Whose is a runner?**
- a. **The workspace's**: a pool for everyone, or an own runner for one member, added by an owner or admin, with a
  token of its own; a pool outlives the person who added it. *Recommended.*
- b. A person's: a device on their account, signed in as them, acting with their role; simpler on the server, but a
  pool stops when that person leaves.
- c. Both, as two kinds.

**D2. How does a runner join?**
- a. **A join code from app.hersir.dev (an hour, once), then Start on app.hersir.dev after comparing its
  fingerprint.** *Recommended*: GitHub's, GitLab's and Tailscale's pattern, and a leaked code is harmless.
- b. The device authorization grant (RFC 8628, in Passport 13.12, turned off in HC today): the runner shows a code, an
  admin approves it in a browser. Nothing to copy, but a person's token, open to "approve this code" phishing, and a
  second step for the workspace.
- c. A reusable key per workspace: simplest to script; Tailscale itself warns "Be very careful with reusable keys!".

**D3. The program without a window.**
- a. **Move the run engine and its loops out of the Tauri crate into a crate of their own (HT-i, 6 to 8 days), once
  batch 2's cards on `runs.rs` are merged; then `hersir-runner` needs no WebKit.** *Recommended*: it is what AGENTS.md's
  layering already asks for, and a server program shouldn't need a desktop's libraries.
- b. Ship the runner inside the `hersir` program, with WebKitGTK installed on the server, and move the engine later:
  sooner, with no move of busy files, but a desktop's libraries on every server.
- c. Option A: the desktop Hersir on a server under a headless compositor; no pools.

**D4. Which CLI logins may a runner use?**
- a. **An own runner: its member's own (their Claude or ChatGPT plan, or their key); a pool: only the company's API key
  or cloud provider.** *Recommended*: the vendors' terms (3.2), and what Grok Build's pools require.
- b. As a, and pools may also hold each member's own login and run each card under its member's (later): more setup on
  every server, allowed in principle.
- c. API keys only, everywhere: simplest to explain; shuts out every member who works on a Claude or ChatGPT plan.

**D5. How does an API key get onto a runner?**
- a. **On the runner only: the vendor's own sign-in, or `hersir-runner key set` over SSH.** *Recommended for v1*:
  nothing passes Hersir Cloud.
- b. Also sent from app.hersir.dev, sealed to the runner's own key (API keys only, never a subscription's token).
  Easier for admins without SSH; the web app's code then handles the key in the browser (P 3.13's risk).

**D6. What may a CLI do inside the box?**
- a. **Everything inside the box** (Codex `danger-full-access`, Claude Code's skip-permissions mode, as a plain user):
  the box and its network allowlist are the boundary, as Codex's and Claude Code's docs advise. *Recommended.*
- b. As on a desktop: `acceptEdits` and Deny at once for the rest. Safer per tool, but a run fails on every command
  nobody listed, since nobody can answer.
- c. The runner's own list of allowed commands in its Claude settings: a middle way that each admin keeps up to date.

**D7. Which systems, and runners for one person?**
- a. **Linux (x86_64 and arm64) first; macOS later with the CLIs' own sandboxes; Windows not planned. Runners only in
  Team.** *Recommended.*
- b. As a, and a headless *host* for Remote in Personal (one person's server as one more tile in the rail, P 3.11),
  built in the same phase.
- c. Linux, macOS and Windows from the start.

**D8. What do teammates see of a run on a runner?**
- a. **Its summary, as from any member's computer; its log stays on the runner for 14 days.** *Recommended*, as T9 a.
- b. Also its log, streamed end to end to the member it ran for (later).
- c. Logs uploaded to Hersir Cloud.

**D9. The word on screen.**
- a. **"Runner"**: *Runners*, *Send to build-1*, "Runs on build-1 for Ana"; the Runners page says once "A runner is a
  server of yours that takes cards." *Recommended*: short, and the word GitHub and GitLab users know.
- b. "Server": plainer, but it meets Hersir Cloud's server and MCP servers on the same screens.
- c. "Cloud agent": the roadmap's name, but the agents are the runner's, and "cloud" suggests Hersir's.

**D10. Anthropic's Commercial Terms.**
- a. **Accept them for Hersir before Cloud Agents ships, and ask Anthropic whether a runner that starts the customer's
  own, unmodified Claude Code counts as "agent infrastructure".** *Recommended*: the legal page asks it of products
  that run Claude Code "in hosted sandboxes or other agent infrastructure", and `PAID-FEATURES.md:181` already lists the
  question for the desktop.
- b. Ship without asking, as the desktop does today.

**D11. The price, against decision 0005's Team plan.**
- a. **Included in Team: as many runners as the workspace has paid seats; more in Business.** *Recommended*: about €0
  to Hersir Cloud (3.5), and only paid seats can send it cards.
- b. €10 a runner a month on top of Team.
- c. Business only.

**D12. When to start.** T's phases 1 to 3 come first, and batch 2's cards on `runs.rs` are waiting in Backlog.
- a. **HT-i once batch 2's `runs.rs` cards are merged (it needs nothing of Teams); HT-h and HC-e once T's HC-d is
  built; the rest in the order of section 8.** *Recommended.*
- b. All of it after T's phase 3 ships.
- c. HT-h and HC-e now, against T's contracts.
