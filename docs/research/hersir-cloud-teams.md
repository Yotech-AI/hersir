# Hersir Cloud Teams: shared workspaces with logins, roles and an audit log, and a team board on app.hersir.dev

Research for HT-131 by the R&D Agent, 18 December 2026. A plan to decide on, not a build: no code, migration or design
was changed, and no card was made.

- **[V]** = verified: in this repository (a file and line, on main at `78b090f0`, Hersir 0.30.0, schema 33), in the
  Hersir Cloud server's repository (project HC, `/home/jefsev/Herd/hersir-cloud` at `66fcaf7`, read only), or on a
  primary source listed in [Sources](#11-sources) with the date it was read. **[I]** = my judgement.
- The one-person plan, `docs/research/hersir-cloud-personal.md`, is cited as **P** with its section (P 3.13 is its
  section 3.13). Its decisions 1 to 12, requirements R1 and R2, choices C1 to C5 and answers A1 to A4 are Jefsev's and
  still count; where Teams has to depart from one, this document says so and puts it to Jefsev in section 10.
- **Words.** Hersir already has a *Team*: the agents' org chart (`#/team`, `src/router.ts:7`) and Settings → Team, the
  team rules (`src/router.ts:31`). So this document calls the shared thing a **workspace**, the people in it
  **members**, and a project in it a **shared project**. The product can keep the name *Hersir Cloud Teams*; the
  screens should say *workspace* and *members* so the two meanings never meet on one screen [I].

## 0. What this plan starts from

**Jefsev's thoughts on the card (18 December)**:

- app.hersir.dev grows: you create a workspace there, invite people, set roles and see an audit log.
- The kanban board comes to app.hersir.dev, with an extra layer: team members are assigned to cards. Each member
  installs Hersir on their own computer, and can take cards there and assign them to themselves.
- The board on app.hersir.dev may start read-only, as a step towards Cloud Agents.

**Jefsev's decision of 18 December** (through the HT Coordinator, in a note on this run): **app.hersir.dev is the one
place for people; the API and sign-in stay on cloud.hersir.dev.** The Coordinator also added **questions 11 and 12, on
the web version of the desktop app**, in two comments on the card. This run could not read the card's comments (no
tool here reaches them, and Hersir's data folder is off limits), so 3.11 and 3.12 answer them as the Coordinator's note
names them: what the web version of the desktop app is for a team, and what someone can do with it without the desktop
app. If the comments ask something else, say so on the card and the answer follows.

**What the one-person plan settled that Teams builds on** [V, P 0 and 0.1, and the code built since]:

| From P | What it means here |
|---|---|
| Decision 4: Laravel at `cloud.hersir.dev`, Fortify with 2FA, Passport, Cashier, Reverb, SQLite with Litestream, R2 in the EU | the same server and stack; a workspace is a few more tables and calls in it |
| Decision 5: email, password and TOTP required for every account | holds for every member: a team gets 2FA for free |
| Decision 6 as Round 3 left it: agents run only on a computer's CLI | holds: a member's cards run on that member's computer, with that member's CLI login |
| Decision 1: end-to-end encryption for backups and for sync | holds for Cloud Backup and Remote; **whether it holds for a shared project is decision T1** (section 10) |
| C1, C3, A3: a project lives on its host, nothing is copied | holds for every project you don't share; **a shared project is copied by design** (to the server and to the members who open it): decision T2 |
| The relay, pairing and Noise (P 3.13, `docs/remote.md`) | unchanged; Teams adds no key that opens them |
| app.hersir.dev served only from a signed release (P 3.13, `.github/workflows/deploy-web.yml`) | unchanged; the workspace pages and the team board ship in that same signed build |

## 1. Summary

1. **A workspace is a set of shared projects on Hersir Cloud.** The server holds the one true copy of a shared project's
   board: its columns, cards, comments, assignees and short summaries of runs. Each member's Hersir keeps a copy of the
   shared projects it opens, so it works offline and its own agents run the cards assigned to that member. Projects you
   don't share stay on their computer, as Remote has them (option B, section 4).
2. **Code, worktrees, `.env` files, run logs, CLI sessions, the Chief's chat, Memory, agents' setups and everything in
   the keychain never leave a computer.** That holds by construction: only an allowlist of tables and fields is ever
   sent (a test fails on a new column that is on neither list), secrets were never in SQLite, the fields that run
   programs stay on their computer as Remote already rules, and text going up is checked for secrets (3.6).
3. **Roles**: owner, admin, member and viewer. Invites by email; every member signs in with password and authenticator;
   removing someone ends their access at once. **The audit log** keeps a year of who did what, hash-chained, with a
   signed head each day that members' Hersirs keep, so the server can't rewrite it unseen (3.4, 3.5).
4. **app.hersir.dev is the one place for people** (decision of 18 December): the workspace's pages, its members, the
   audit log and the team board, built from the same screens as the desktop and deployed only from a signed release.
   Sign-in, the API and Reverb stay on cloud.hersir.dev (3.7, 3.11).
5. **Phases**: 1. workspace, invites, roles and audit log; 2. a read-only board on app.hersir.dev, published by the
   computer the project lives on; 3. assigning members and taking cards on your own computer, with claims on the
   server; 4. Cloud Agents. **Eleven cards**: five for HC, six for HT, about 45 to 60 agent-days (section 8).
6. **Cost**: about €0 extra a month up to 10 teams and €20 to €40 at 100; the Team plan as `docs/PAID-FEATURES.md`
   has it (€10 a seat a month yearly, €12 monthly, at least 2) more than covers it (3.10).
7. **The decision that shapes the rest (T1)**: may Hersir Cloud read a shared project's board? Recommended yes, for the
   board only, so the server can enforce roles, keep an honest audit log and serve the web board; the alternative is
   end-to-end encryption with a key per workspace, about half again as much work, with a weaker audit log.

## 2. The project now

### 2.1 What Hersir does for its users

Hersir (0.30.0, `src-tauri/tauri.conf.json:5`) is a desktop app for Linux, macOS and Windows: clients, projects and
cards on a board, worked by local coding agents (Claude Code, Codex and other CLIs) in git worktrees, with one chat with
**the Chief**, a **Coordinator** per project that turns requests into cards (`crates/gizai-core/migrations/
0031_coordinators.sql:1-11`), and feature batches (`0033_batches.sql`) [V]. It is free and works without an account.
**Hersir Cloud** (Hersir Personal, €5 a month or €48 a year with VAT, `hersir-cloud/config/hersir.php:110-134`) adds
Cloud Backup, end-to-end encrypted, and **Hersir on your other devices**: another computer's Hersir, or the web app at
app.hersir.dev, sends a host's own commands to it through the relay, end to end (`docs/remote.md:1-9`) [V]. The web app
shows only the Chief's chat today; every other place says to open it on a computer (`src/web/WebApp.tsx:1-12`,
`design/hersir-phone.md:12-23`) [V].

There are no workspaces, members or roles anywhere yet: the server's tables are accounts, devices, pairings, backups,
pushes and Stripe's (`hersir-cloud/database/migrations/`), and no file in its `app/` or `routes/` names a team or a
workspace [V].

### 2.2 How it is built

| Part | What it does | Where |
|---|---|---|
| Core | SQLite store, the workflow, runs and claims, the Chief's chat; never imports Tauri | `crates/gizai-core` (schema 33, `src/db.rs:17`) |
| Agents | CLIs, worktrees, the OAuth client, the keychain, release signatures | `crates/gizai-agents` (keychain service `hersir`, `src/secrets.rs:24`) |
| Cloud client | Hersir Cloud's API, backups, keys, the relay, pairing, Noise, the Pusher client for Reverb, pushes | `crates/gizai-cloud-client/src/*` (about 6,800 lines) |
| App | the Tauri adapter; Remote's host and device side | `src-tauri/src`, `src-tauri/src/remote/*` (about 5,400 lines) |
| UI | React; talks to the app only through `src/api.ts`; the window's workspace (this computer or a host) in one store | `src/`, `src/lib/hosts.ts:1-11` |
| The web app | the same `src/` built by `npm run build:web` with its own entry, client, pairing, sign-in and service worker | `web.html`, `src/web/*` |
| Its deploy | only a signed release's files, after Jeffrey's approval, to Cloudflare as static files; every host checks daily that it serves exactly those | `.github/workflows/deploy-web.yml:1-24`, `src-tauri/src/remote/check_web.rs:1-15` |
| Server | Laravel 13 with Fortify, Passport, Cashier, Reverb; SQLite with Litestream to R2 EU; one Forge-managed Laravel VPS Medium in Frankfurt (2 vCPU, 4 GB) | `hersir-cloud`, `RUNBOOK.md:5-10`, `PROTOCOL.md` |

[V for every row.] Tests, build and release: `cargo test --workspace`, `npm test`, `npm run build`,
`scripts/ui-test.sh`; CI on three systems; a release is a signed `vX.Y.Z` tag on `production` (`AGENTS.md`,
`docs/RELEASING.md`). Hersir ships often: at least eight releases from 24 November to 17 December 2026 (`git tag`) [V].

### 2.3 What Teams touches, and what the code says about it

1. **One organisation per database** [V]. `util::org_id` takes the first organisation (`crates/gizai-core/src/
   util.rs:4-6`), and every row hangs off it. So a shared project can't be "another organisation" on a member's
   computer without touching hundreds of queries; it has to be a project in the member's own organisation, marked as
   shared (5.2).
2. **Keys and identifiers are unique per organisation** [V]: `UNIQUE (org_id, key)` on projects (`0001_init.sql:147`)
   and `UNIQUE (org_id, identifier)` on cards (`:265`). A shared project `HT` can't open on a computer that has its own
   `HT`; the join must say so and offer to rename the local one (3.3).
3. **People are actors** [V]: `actors` with `kind` person or agent, a handle and an email (`0001_init.sql:15-28`). A card
   has an `assignee_actor_id` (person or agent), an `owner_person_id` and a `pinned_actor_id` (`:235-266`). Members
   become person actors on every copy, under the same id everywhere (5.2).
4. **Columns belong to a team of agents** [V]: `workflow_states.team_id` (`0001_init.sql:67-77`); the agents on a column
   are rows of `column_agents` (`0011_column_agents.sql`). So a shared project's columns can be shared while the agents
   on them stay each member's own.
5. **Claims are local** [V]: a run claims its card in the same write that makes the run, with a 50-minute lease
   (`crates/gizai-core/src/runs.rs:9, 96-126`), and the dispatcher skips claimed cards and picks cards per agent
   (`workflow.rs:186-215`). Two computers can't see each other's claims: a shared card needs a claim on the server.
6. **The `changes` table is a feed, not a log to replay** [V]: it holds summaries for the activity feed
   (`db.rs:447-470`), some writes log nothing, and its clock is not a hybrid logical clock (P 2.4 found this; still so
   on main). Sending a shared project's changes needs capture of its own, as P 3.7 designed with triggers.
7. **Secrets are never in SQLite** [V]: `0001_init.sql:378-379`; they live in the OS keychain (`secrets.rs:24`). A
   setting that is only true on one computer is on `THIS_COMPUTER` and "Sync … will send the shared settings only"
   (`crates/gizai-core/src/scope.rs:6-12`).
8. **Remote already rules which fields run programs** [V]: from another device, `save_project` may not change the folder,
   `worktreeCopy`, `worktreeInstall`, `worktreeSetup`, `previewCommand` or `leadMayMerge`, and `save_settings` may not
   change the programs, ports and data folder (`docs/remote.md:170-206`, `src-tauri/src/remote/dispatch.rs:242, 429`).
   The same list is what a shared project must never carry to another member's computer (3.6).
9. **The server knows devices and accounts, not people in groups** [V]: Reverb's channels are the account's
   (`private-account.<user>`) and a pair's (`private-remote.<host>.<device>`), each checked in
   `hersir-cloud/routes/channels.php`; the entitlement has one plan, `personal`, with `features: ["backup","remote"]`
   (`PROTOCOL.md:511-547`); CORS lets only `https://app.hersir.dev` call `api/v1/*`, `oauth/token` and
   `broadcasting/auth` from a browser (`config/cors.php:18-22`); the PWA signs in as the public client *Hersir web*
   with PKCE (`RUNBOOK.md`, set-up step 2.8).
10. **The prices on the account page include VAT** [V] (`hersir-cloud` HC-11, `config/hersir.php:110-112`): right for
    consumers buying Personal; a team plan is bought by businesses (3.10).
