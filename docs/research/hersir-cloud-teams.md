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

## 3. The feature

### 3.0 What it should do, and the architecture

**What it should do** (the card, and `docs/PAID-FEATURES.md:142-150`, Phase 3): a team shares a workspace on Hersir
Cloud, with invitations by email, roles and an audit log kept a year with a CSV export. A member's people, assignments,
comments and activity show real people. Removing a member ends their access; what is already on their disk can't be
pulled back, and the terms say so. The board comes to app.hersir.dev, read-only first; then members are assigned to
cards and take them on their own computer, where their own agents run them. It must lead towards Cloud Agents. Out of
scope: any code, migration or design, and the PWA's and app.hersir.dev's own design (5.1 says what Teams needs from
them).

**The roadmap's words** [V, hersir.dev/roadmap, read 2026-12-18]: *In research*: "**Hersir Cloud Teams**: Shared
workspaces for a team, with logins, roles and an audit log." and after it "**Cloud Agents**: Your agents keep working on
a server of yours, connected through Hersir Cloud." Before them on the page: *Paid extras, with Hersir Personal*: Cloud
Backup and Work across devices (shipped), The Chief on your phone (planned); and Hersir 1.0 (planned).

**The architecture recommended** (option B, section 4) [I]:

```
 Ana's PC (Hersir)                       Hersir Cloud, cloud.hersir.dev (Frankfurt)          app.hersir.dev (a signed release)
┌───────────────────────────────┐       ┌──────────────────────────────────────────┐       ┌───────────────────────────────┐
│ her own projects: stay here   │       │ accounts, 2FA, devices, plans (as today) │       │ the workspace: members, roles,│
│ shared project HT, a copy:    │ HTTPS │ workspaces, members, invites, roles      │ HTTPS │   invites, audit log, plan    │
│   columns, cards, comments,  ─┼──────►│ shared projects: the true copy of their  │◄──────┼─ the team board: read-only,   │
│   run summaries               │changes│   board (no code, logs or secrets)       │  API  │   then writable               │
│ her agents, CLI logins,       │◄──────┼─ the change feed (seq), claims,          ├──────►│ the chat with your own        │
│ keychain, worktrees, .env,    │Reverb │   the audit log (hash chain, signed head)│Reverb │   computers (Remote, E2E)     │
│ run logs, the Chief, Memory:  │ ring  │ the relay for Remote (unchanged, E2E)    │       └───────────────────────────────┘
│ never leave                   │       └──────────────────────────────────────────┘
└───────────────────────────────┘                  ▲ a claim before each run of a shared card
 Ben's MacBook (Hersir): the same shared project HT as a copy; its agents run only the cards Ben took
```

- **One true copy per shared project, on the server.** A member's Hersir keeps a copy of each shared project it opened,
  in its own database, so its board, its agents, the Chief and the project's Coordinator work on it as on any project,
  also offline.
- **Only the board travels.** Columns, cards, comments, labels, assignees and short run summaries; never code, logs,
  sessions, setups or secrets (3.2, 3.6).
- **A shared card runs only on the computer of the member who took it**, after a claim on the server, with that
  member's agents, CLI login and permission modes (3.3, 3.8).
- **Everything that isn't shared is untouched**: personal projects, Remote, Cloud Backup and their keys.

### 3.1 Question 1: sync

**One source of truth per shared project: Hersir Cloud's copy** [I]. Several copies exist (each member's computer, an
open web tab), but only the server's decides; the others follow it. Projects that aren't shared keep Remote's rule of
one host and no copies (P 3.11).

**What goes up**: a shared project's own row (name, key, colour, status, goal, the repository's link and main branch),
its columns (name, category, order, next column, WIP limit), its cards (the fields of 3.2), comments, labels, the
cards each builds on, its batches, and run summaries. **What never does**: everything in 3.2's last rows and 3.6.

**How a change travels** [I; P 3.7's capture, with the server's order instead of a client-side merge]:

1. A write to a shared row goes through `Db::write` as today (`crates/gizai-core/src/db.rs:394`). A trigger, generated
   from one list of shared tables and columns, adds the changed fields to `cloud_outbox` in the same transaction, with
   the row's version before the write. Rows of projects that aren't shared, and fields not on the list, are never
   captured. The existing write code doesn't change.
2. Hersir sends the outbox in order: `POST /api/v1/workspaces/{ws}/changes` (5.3), each change with its base version.
3. The server checks, per change: the member's role allows this table, field and operation; the references hold (a
   card's column is one of its project's; an assignee is a member); the base version where a long text needs it (3.3).
   It applies the change to its copy, gives it the workspace's next sequence number, writes the audit events of 3.5, and
   rings `ws.changed { seq }` on Reverb's `private-workspace.<ws>`.
4. Every member's Hersir and every open app.hersir.dev tab fetches `GET /api/v1/workspaces/{ws}/changes?after=<seq>` and
   applies what came, with capture off. A sender gets its own changes back with their numbers: that is how it knows they
   stood.
5. Your own Hersir shows your change at once. A refused one is put back to the server's state, with a line that says why
   (3.3).

A computer that opens a shared project for the first time downloads its rows (`GET …/projects/{id}/rows`) and then
the changes after that point. No hybrid clock, no client-side merge and no conflict-free data types are needed: the
server sees the data and puts every change in one order, which is what Linear does for its issues (3.9) [I].

**Offline**: the copy reads and writes as usual; writes wait in the outbox and go when the network is back, in order,
each checked again then. No agent starts a shared card without a claim from the server, so none starts offline
(P decision 6's rule comes back, for shared cards only); a run already going goes on (3.3).

**The cost of keeping each computer in step** [I, on P 3.15's figures]: Reverb already runs beside the app
(`RUNBOOK.md`, *Reverb*), so a workspace adds one private channel and a ring per burst of changes; the data comes over
HTTPS. A card's change is about 1 KB. A busy team of five with its agents makes perhaps 2,000 to 5,000 changes a working
day, so each open computer fetches at most a few MB a day. At 100 teams of five, with two computers and a tab each, that
is about 1,500 open sockets, inside what one Reverb process with its event loop holds (P 3.15 planned 5,000 a server).
While Reverb can't be reached, Hersir asks every 30 seconds and once at each reconnect, so nothing depends on the ring.
Polling alone would work too, but a board two people use at once and that lags 30 seconds looks broken.

### 3.2 Question 2: who owns which data

| Data | Owned by | Leaves the computer? | Where it lives |
|---|---|---|---|
| The workspace: name, plan, seats | the workspace | yes | the server |
| Members, their roles, invites | the workspace | yes | the server; members' names and handles on every copy |
| A shared project: name, key, colour, status, goal, client's name, the repository's link and main branch | the workspace | yes | the server and each copy |
| Its columns: name, category, order, next column, WIP limit | the workspace | yes | the server and each copy |
| Cards: identifier, title, description, acceptance, column, order, priority, labels, assignee, owner, due date, estimate, builds on, batch, hold and its reason, branch name, pull request link | the workspace | yes, after the secret check (3.6) | the server and each copy |
| Comments, by people and by agents | the workspace | yes, after the secret check | the server and each copy |
| Run summaries (below) | the workspace, written by the computer that ran it | yes | the server and each copy |
| The audit log | the workspace | n/a | the server only |
| Which agents work which column, and whether a column starts its cards by itself | the computer | no | `column_agents`, `workflow_states.auto` on each copy, kept out of the shared list |
| Agents: instructions, CLI, model, tools, permission modes, MCP servers, folders | the computer | no | that computer |
| Code, the main checkout, worktrees, branches before they are pushed | the computer (and the git host) | no; git pushes to the team's own repository as today | that computer |
| `.env` files, the worktree copy, install, setup and preview commands, the project's folder | the computer | no | that computer (Remote's host-only fields, 2.3 item 8) |
| Run logs, tool calls, diffs, screenshots, the run's CLI session | the computer | no | `runs/` and the CLI's own folder |
| The Chief's chat, Coordinators' chats, their CLI sessions | the computer | no | that computer |
| Memory, docs, files on cards | the computer | no, in these phases | that computer; a shared card says "3 files on Ana's PC" |
| Clients' contacts, IBANs, budgets, rates | the computer | no | that computer; a shared project names its client only |
| CLI logins, API keys, MCP and git hosts' tokens, Hersir Cloud's token, device keys, the account key | the computer's keychain | never | the OS keychain (`secrets.rs:24`) |
| Projects that aren't shared, and everything on them | their host | never, except through Remote, end to end | their host (P 3.11) |
| Sign-ins, 2FA, devices, billing | the account (YoTech's as controller) | n/a | the server, as today |

**What a card's run shows the team** [I]: the agent's name and role, the member, the computer's name, the CLI and
model, when it started and ended, its status and outcome (ready for testing, QA passed or failed, needs a decision),
the summary the agent wrote on its result line, the branch, the pull request link and the last commit. It's what a
teammate needs to know who works on what and how it went. **What stays local**: the run's log, its tool calls and
answers, its diff, its screenshots, its prompts and its session. A teammate who needs more asks the member, or reads the
pull request. Showing a run's log to a teammate on request, end to end through the relay, could come later (section 10,
T9).

### 3.3 Question 3: conflicts

| What happens | The rule | What you see |
|---|---|---|
| Two people move one card | the server's order: the later move stands | the card moves to where it is now; its activity shows both moves ("Ana moved HT-12 to Review") |
| Two people change different fields of one card | both stand (field by field) | nothing special |
| Two people change the same short field (title, column, priority, assignee, due date, labels) | the later one stands | the activity shows both |
| Two people edit the description or the acceptance at once | a version check: the save based on an older version is refused, nothing is lost | "Ana changed this description while you wrote. Yours is kept below." with **Use mine** and **Keep Ana's** |
| A card is deleted while someone edits it | the delete stands; the edit is refused | "HT-12 was deleted by Ana." An owner or admin can restore it |
| Two computers take the same card | a claim on the server: the first one stands, the second gets 409 | "Taken by Ana on PC", and your agents leave it |
| The same member takes a card on two of their computers | the same claim | "Taken by you on PC" |
| A member works offline | the copy reads and writes; writes wait and go when back, each checked again; no new run of a shared card starts (no claim offline); a run already going goes on | a quiet line in the sidebar's foot: "Offline: 3 changes wait to be sent"; a refused one: "Not sent: HT-12 was moved to Done by Ben. Your change is kept here." with **Try again** and **Drop** |
| A run's claim ran out while its computer was offline, and someone else took the card | the new claim stands; the first run's work stays on its branch | "Your run on HT-12 went on while you were offline, but Ben took the card. Its branch is kept." |
| A card made offline | the server gives the number when it arrives | "HT-?" until then; links hold, since they use the card's id |
| A shared project's key is taken on this computer | the join is refused until one of the two is renamed | "You already have a project HT on this computer. Rename it to open the workspace's HT here." with **Rename mine** |
| A member was removed or became a viewer while offline | the waiting changes are refused | "You can only view Yotech's projects now." or "You were removed from Yotech." (3.4) |

**The claim** [I, P 3.7's design for one account, now per workspace]: `POST /api/v1/workspaces/{ws}/claims` with the
card and the run, before the run starts and in the same step as the local claim (`runs.rs:96-126`); a lease of 30
minutes, renewed every 5 minutes while the run lives, released when it ends. A computer that dies leaves a lease that
runs out. The local lease of 50 minutes (`runs.rs:9`) stays for the local dispatcher.

### 3.4 Question 4: sign-in and roles

**Accounts.** A member is a Hersir Cloud account: email, password and authenticator, required (P decision 5). One
account can be in several workspaces and keeps its own Personal plan if it has one.

**Invites** [I]: an owner or admin enters an email and a role on app.hersir.dev. The server emails a link to
`https://app.hersir.dev/invite#t=<token>` (the token after `#` never reaches a server log), valid 7 days, used once,
stored as a hash. The person signs in or signs up on cloud.hersir.dev (with 2FA set up before anything else, as today),
comes back, and accepts. Pending invites are listed and can be withdrawn. An invite counts towards the seats only once
accepted.

**Roles** [I; Linear's and GitHub's in 3.9]:

| May | Owner | Admin | Member | Viewer |
|---|---|---|---|---|
| See the shared projects: board, cards, comments, run summaries, activity | ✓ | ✓ | ✓ | ✓ |
| Comment, make and edit cards, move them, labels | ✓ | ✓ | ✓ | |
| Assign a card to a member, and take a card (their own computer runs it) | ✓ | ✓ | ✓ | |
| Delete a card | ✓ | ✓ | the cards they made | |
| Share a project of theirs into the workspace | ✓ | ✓ | ✓ (T4) | |
| Change a shared project's columns, archive or stop sharing it | ✓ | ✓ | the projects they shared | |
| Invite people, change roles (not an owner's), remove members | ✓ | ✓ | | |
| See and export the audit log | ✓ | ✓ | | |
| Plan, seats, billing; delete the workspace; make another member an owner (several are allowed) | ✓ | | | |

- **Viewers read only** in these phases: no comments, since a comment is text another member's agent may read (3.6).
  A client-facing guest on one project is *Share with a client* (`PAID-FEATURES.md`, *Later*), not a role here.
- **Every project in the workspace is seen by every member** in v1. Private projects inside a workspace (Linear's
  private teams) can come later; until then, a project for fewer people stays out of the workspace.
- **Admin actions ask for the authenticator's code again** (step-up): removing a member, changing a role, exporting
  the audit log, deleting the workspace, giving ownership. The server checks the code itself, so a stolen web token
  alone can't do them [I].

**How a desktop Hersir signs in** [V the flow, P 3.4 and `PROTOCOL.md`, *Signing in*; I the rest]: as today, through
the browser with `oauth.rs` against Passport, and the computer's own token (scope `cloud`). Membership isn't in the
token: the server checks the member's role on every workspace call, so a role change counts at the next call. In
Settings → Hersir Cloud the computer lists the account's workspaces and offers **Open on this computer**: only then does
it download the workspace's shared projects (`POST …/devices`, 5.3), so a laptop doesn't fill with a team's board
unasked, and the server knows which computers hold a copy.

**Leaving and removing someone** [I]:

- **Remove** (an owner or admin, with the code) ends the membership at once: the next call from any of that person's
  computers gets 403 for that workspace, their channel subscriptions are refused at the next connect, and Reverb sends
  `member.removed` on their account's channel.
- **Their computers** then delete the workspace's copies (the rows of its shared projects, its members, its outbox) and
  say "You were removed from Yotech. Its projects are gone from this computer; your branches and worktrees stay." A
  modified Hersir could keep them: what is on someone's disk can't be pulled back, and the terms say so
  (`PAID-FEATURES.md:147`).
- **Their cards**: claims they hold are released; the cards they were assigned stay assigned until an admin chooses
  **Reassign** or **Unassign all**, so nothing moves without a person deciding.
- **Leave** works the same for yourself. **The last owner can't leave** before making another member an owner.
- **A member's account deleted** (the account page's Delete account) removes them from every workspace first; a
  workspace whose only owner deletes their account is deleted too, after a warning that lists it.

### 3.5 Question 5: the audit log

**Two logs, for two purposes** [I, as GitHub and Linear do it, 3.9]: a card's **activity** shows every change to it to
everyone who can see the card (it exists today, `task_activity`), and the workspace's **audit log** keeps the events
that matter for security and accountability, for owners and admins.

| Kind | Events |
|---|---|
| The workspace | created, renamed, plan or seats changed, ownership given, deleted |
| Members | invite sent, withdrawn, accepted, expired; role changed; removed; left |
| Computers | a computer opened the workspace (account, computer's name), closed it, wiped after a removal |
| Shared projects | shared (by whom, from which computer), stopped sharing, archived, deleted; a column added, renamed, removed |
| Cards | deleted, restored; taken, released, a claim that ran out |
| Runs on shared cards | started and ended (member, computer, agent, CLI, outcome) |
| Comments | deleted (who and when; not the text) |
| The audit log itself | exported (who, which dates) |

- **What an event holds**: when, who (member and computer), what (the kind), on what (ids and identifiers like HT-12,
  not titles or text), and the IP address. Card titles and comments stay out, so the log holds as little personal data
  as it can.
- **Who sees it**: owners and admins, on app.hersir.dev, with a CSV export. A member can ask an admin for the events
  about themselves (their right of access, below).
- **How long**: a year, then deleted, as `PAID-FEATURES.md` planned (a longer time is Business). **IP addresses are
  cleared after 30 days**, as the server's privacy policy already says for its logs (P 3.3, *Monitoring*).
- **Sign-ins, 2FA and devices** aren't the workspace's: they're the account's own log, which YoTech keeps as controller.

**Tamper evidence** [I; the idea of a hash chain with signed heads, as Certificate Transparency's log, RFC 6962, 3.9]:

1. Each event's hash is SHA-256 over the hash before it and the event's canonical JSON, in one chain per workspace.
2. Once a day the server signs the chain's head (`{ workspace, day, seq, hash }`) with an Ed25519 key of its own, whose
   public key Hersir has built in, as it has the entitlement's (`PROTOCOL.md:549-555`).
3. Each member's Hersir with an owner's or admin's role fetches the head daily and keeps the heads it has seen; it asks
   for the events between its last head and the new one and checks the chain. A history the server changed no longer
   leads to a head Hersir kept, and Hersir says so: "Yotech's audit log changed after this computer saw it on 12 Jan.
   Tell YoTech."
4. The nightly copy of the server's database already goes to a bucket locked for 30 days (`RUNBOOK.md`, set-up 1.4), so
   even a leaked key can't rewrite last month.
5. **Deleting after a year** cuts the chain at a checkpoint whose hash is kept, so what is left still checks.

This makes the log *tamper-evident*, not tamper-proof: the server could refuse to answer, but it can't rewrite what
members' computers have already seen without them noticing.

**GDPR, for the S.L. in Spain** [I, research and not legal advice; the lawyer's review of P 3.9 gets these lines]:

- **Roles**: for the workspace's data and its audit log, the customer (the team's company) is the controller and YoTech
  its processor, under the DPA Hersir Cloud already plans (P 3.9, row 5); for accounts, sign-ins and billing, YoTech is
  the controller. A member's name and email in the log are personal data.
- **Legal basis**: the customer's legitimate interest in security and accountability (GDPR art. 6(1)(f)); kept a year,
  which is in the range data protection authorities give for activity logs (3.9 has the source).
- **Employees**: an audit log of a work tool records what employees do. In Spain the employer must set and tell its
  staff the rules for its digital tools (LOPDGDD art. 87) [I]: Hersir gives the customer a short text for it, and the
  invite email says that the workspace keeps an audit log.
- **Rights**: access (an export of a member's own events, by an admin or by YoTech on request); erasure is refused for
  the year the log is kept, where the log is needed for security or for claims (GDPR art. 17(3)(e)), and the privacy
  notice says so.
- **Breaches**: under option B the server holds the board in a form it can read; a breach of it is notifiable by the
  customer to its authority (GDPR art. 33), which end-to-end encryption would have avoided (P 3.2, *GDPR exposure*).
  That is the cost of T1, and why the board, not the code or the clients' details, is all that goes up.

### 3.6 Question 6: keys and secrets

**What never leaves a computer**: CLI logins and API keys, MCP servers' and git hosts' tokens, Hersir Cloud's own token
and keys, `.env` files, repository credentials, the code, run logs, CLI sessions, Memory and agents' setups. **How the
design makes that hold** [I unless marked]:

1. **An allowlist, not a denylist.** Only the tables and fields in one list in the core are ever captured (3.1); every
   table and column must be on the shared list or the local list, and a test fails on one that is on neither (P 3.7 had
   the same test). A new column is local until someone puts it on the shared list in a reviewed card.
2. **Secrets were never in SQLite** [V] (`0001_init.sql:378-379`): even a bug that sent a whole table couldn't send a
   key, since keys are only in the OS keychain.
3. **What runs programs stays local** [V the list, `docs/remote.md:170-206`]: the project's folder, `worktreeCopy`
   (which copies files such as `.env` into worktrees), `worktreeInstall`, `worktreeSetup`, `previewCommand` and
   `leadMayMerge` are never shared, so no member can make another member's computer run a command or copy a file. Each
   member sets them on their own computer when they open the project.
4. **Text going up is checked for secrets.** Card descriptions, comments (agents' above all) and run summaries pass a
   check for well-known secret shapes (private keys, `sk-ant-`, `ghp_`, AWS keys, `.env`-style `KEY=value` lines with
   long random values) before they are sent. A match isn't sent: "This comment looks like it holds a secret, so Hersir
   didn't share it. Edit it, or keep it on this computer." Gitleaks' rule set (MIT) is a starting list.
5. **No files in these phases**: files on a shared card stay on the computer that has them (3.2).
6. **The server reads only the board** (option B): it holds no key to anything else. Its disk is the VPS's, its copies
   are on R2, which encrypts at rest, and the nightly copy is locked (`RUNBOOK.md`, set-up 1).
7. **The keys of the one-person plan don't change** [V, P 3.2 and 3.13, `docs/remote.md`]: the account key still only
   opens Cloud Backup's copies; device keys and Noise still only open Remote's sessions; the web app still holds its own
   non-extractable device key and never the account key. A workspace adds **no** key: its members reach its board with
   their account's token and the server's checks. A member's Cloud Backup still backs up their copy of a shared
   project, end to end, like the rest of their database.

**What the server can read**, under option B: the shared board of 3.2 (titles, descriptions, comments, names, run
summaries), the audit log, and what it reads today (accounts, devices, metadata). **Under option C** (end-to-end, a key
per workspace): only ciphertext, sizes and times; roles and the audit log then rest on members' computers (section 4).

**What a cloud board may show**: exactly the shared board, to the roles of 3.4; never a run's log, a file, a diff or a
screenshot.

**One more risk, between members** [I]: a card's text becomes part of the prompt of the agent that runs it. A member, or
someone who took over a member's account, could write a card that tells another member's agent to send secrets
somewhere. The design limits it: a card runs only on the computer of the member who **took** it (a card assigned to you
by someone else waits for your **Take**), under your own agents' permission modes and your answers to permission
questions (A2 of the plan); viewers can't write; the card shows who wrote and last changed its text; and the audit log
shows who changed what. Section 7 lists it with the rest.

### 3.7 Question 7: the board on app.hersir.dev

**In three steps** [I]:

1. **Read-only** (phase 2): the workspace's shared projects, each board, a card with its description, comments,
   assignee, run summaries and activity. For every role.
2. **Planning** (phase 3): members make, edit, move and comment on cards and assign them, also **Assign to me**.
3. **Taking** (phase 3): a member takes a card in their own Hersir (**Take**, or the Take waiting for them after someone
   assigned it). On app.hersir.dev, **Assign to me** plans it and their Hersir shows it under *Waiting for you* with
   **Take**. A web app paired with that member's computer through Remote could also send **Take on PC** there, end to
   end, since that is one of the host's own commands; that is a later convenience.

**How app.hersir.dev stays a signed release's code while it shows a team's data** [V the deploy, I the rest]:

- The workspace pages and the board are part of `npm run build:web`, in this public repository, so they ship only in a
  signed release and deploy only through `deploy-web.yml` after Jeffrey's approval (`.github/workflows/deploy-web.yml:
  1-24`), and every host with Remote on checks daily that app.hersir.dev serves exactly those files
  (`check_web.rs:1-15`). Nothing changes there.
- The data comes from cloud.hersir.dev's API with the member's own token from the *Hersir web* sign-in (PKCE), which
  CORS already allows from app.hersir.dev only (`config/cors.php:18-22`); the web app's Content Security Policy already
  limits where it may connect (`src/web/csp.test.ts`).
- Under option B, a changed web app could read the team's board with a member's token, but no more than that member may,
  and admin actions need the authenticator's code (3.4). Under option C, the web app would hold the workspace's key, and
  the signed deploy would be all that stands between a taken-over Cloudflare account and the team's board.
- **The cost**: a change to a Teams page ships only with a Hersir release. Hersir releases often (2.2), and the server
  must keep answering the web build of the release before, as it does for older desktops.

### 3.8 Question 8: towards Cloud Agents

What this phase must already get right, so agents running in the cloud can take cards later [I]:

1. **A claim names a runner, not a person.** The server's claim holds the computer (a `device`) and the member; a cloud
   runner is one more kind of device (`kind: runner`, beside `desktop` and `web`), so a claim needs no change.
2. **The card is complete on the server**: its text, acceptance, comments, builds-on and batch are shared rows, so a
   runner that reads only the server has everything a local agent has, and the repository's link and main branch are on
   the shared project (its local folder isn't).
3. **One shape of run summary**, whoever ran it: a cloud run reports the same summary as a member's computer.
4. **Taking is the act that starts work**, and a role may take: a later role or switch *May start cloud runs* fits the
   matrix of 3.4 without changing the rest.
5. **The engine stays in the core**: the workflow, runs and claims are in `crates/gizai-core`, which never imports Tauri
   (`AGENTS.md`), so a headless Hersir (`hersir serve`, `PAID-FEATURES.md:151-158`) can run the same engine on a server
   with the same copy of a shared project.
6. **What Cloud Agents will still need, and Teams doesn't decide**: where the CLI's login comes from (Hersir never sells
   inference; the customer's own key, `PAID-FEATURES.md:157-158`), sealed to the runner; the runner's own sandbox; and
   how a server of the customer's own (the roadmap: "a server of yours") connects to Hersir Cloud. A research card of
   its own (section 8, phase 4).

### 3.9 Question 9: how others do it, and what to borrow

All read 2026-12-18 (section 11).

| | Linear | GitHub (organisations and Projects) | Paperclip |
|---|---|---|---|
| What it is | issue tracker, server-hosted | code host with project boards | open-source (MIT) "orchestration for teams of AI agents": a Node.js server and React UI, many organisations per deployment |
| Roles | workspace owner (Enterprise), admin, team owner, member, guest (restricted to chosen teams); on Free every member is an admin | owner (advises "no less than two people"), member, moderator, billing manager, security manager, outside collaborator; a project gives read, write or admin | owner, admin, operator (the default for invites), viewer; "the only difference between Owner and Admin is `users:manage_permissions`"; agents act for a responsible user, whose permission a write needs too |
| Removing someone | suspend: "lose all access immediately", kept in the list "for historical purposes", their OAuth grants revoked | removal from the organisation | not described |
| Audit log | Enterprise only, "only workspace owners", kept 90 days, API and a webhook stream, no file export | "only owners", 180 days, Git events 7 days, JSON or CSV export, API on Enterprise Cloud | "every mutation … produces an activity record", kept permanently, CSV export up to 10,000 rows, and each export is itself logged (`audit.exported`) |
| Sync | the server puts every change in order with a rising sync id; clients keep a partial copy in IndexedDB, apply their edits at once, send them as transactions, roll them back when refused, and resend after being offline (a write-up Linear's CTO called correct) | server-rendered | server-held |
| Price | Free, Basic $10, Business $16 a user a month (yearly); private teams and guests from Business; audit log, SAML and SCIM on Enterprise | not compared | free (self-hosted) |

**What to borrow** [I]:

1. **Linear's sync model** is option B's: the server orders, the client applies its edits at once and rolls back a
   refused one, and resends after being offline. It is proven at scale without conflict-free data types.
2. **An audit log for owners and admins, with CSV export**, as GitHub has it; **a year** is longer than Linear's 90 days
   and GitHub's 180, and inside the CNIL's six months to one year (below): a reason to buy Team, not only Business.
3. **Log the export itself**, as Paperclip does.
4. **An agent's write counts as its member's** (Paperclip's responsible user): the changes an agent makes on a shared
   project are sent with its member's token and checked against that member's role, and shown as "Frontend agent for
   Ana".
5. **Several owners are allowed** (GitHub advises two), at least one always.
6. **Guests per project and private projects later** (Linear has both from Business): not in v1.
7. **The Laravel starter kit's team code** (MIT): `laravel new --teams` gives teams, invitations with an expiry and an
   accepted time, roles Owner, Admin and Member with permissions such as `invitation:create`, a membership middleware
   and a prune of expired invites. Hersir Cloud was made without `--teams` (P 3.10, row 0), so HC copies these pieces
   by hand, renamed to workspaces, rather than reinstalling.

**For option C, the end-to-end alternative** [V the sources; I the conclusion]: Bitwarden shares an organisation's key
by encrypting it to each member's public key, and those keys "cannot be rotated"; a removed member's client "may retain
access to this read-only data for a short time". MLS (RFC 9420) is the standard that does group keys with removal
properly (forward secrecy and post-compromise security), and OpenMLS (MIT, 0.9.2, Rust) implements it, but lists the
browser's `wasm32` target as "Unsupported, but built on CI". So C means either Bitwarden's simple model, which can't
take a removed member's access back for new data without a re-key Hersir would build itself, or MLS, which the web
board can't use yet.

**The data authorities on logs**: the CNIL recommends keeping activity logs "between six months and a year" and to
"timestamp and sign logs from their creation", and says logs "may reveal … professional behaviour" of the people in
them; the AEPD's guide on data protection by default treats a log's retention, its actions and its detail as settings
to choose, without a fixed period [V].

### 3.10 Question 10: cost and price

**What Teams adds to the server** [I, estimates]: a busy team of five keeps perhaps 5,000 cards, 30,000 comments and
20,000 run summaries a year in its shared projects, and 50,000 audit events: 60 to 100 MB a year in SQLite. Reverb gets
two or three sockets per member. No files and no R2 objects of its own (3.2); the nightly copy and Litestream grow with
the database. Invite emails go through Resend, as the server's emails do now.

The server today is a Laravel VPS with 2 vCPU, 4 GB and 80 GB, which Forge's price list puts at $25 a month on Hobby,
$24 on Growth and $21 on Business; the next sizes are 2 vCPU with 8 GB at $44, $42 and $37, and 4 vCPU with 8 GB and
160 GB at $50, $48 and $43 [V, vps.forge.laravel.com's price list, currency not labelled, read 2026-12-18]. R2's
storage goes from $0.015 to $0.0185 a GB-month in 2027 [V].

| A month, EUR, excl. VAT ($1 = €0.90) | 10 teams of 5 | 100 teams of 5 | 1,000 teams of 5 |
|---|---|---|---|
| Seats | 50 | 500 | 5,000 |
| Database (shared projects and a year of audit log) | about 1 GB | about 10 GB | about 60 to 100 GB |
| Server | the VPS there: €0 | the next size up: about €20 more | a database that outgrows one VPS's disk: Postgres on its own server, or a bigger disk and a second app server, with Reverb on its own and Redis between them (Reverb's docs): about €150 to €300 more |
| Email (invites) | €0 | about €5 | about €15 |
| **Extra for Teams** | **about €0** | **about €20 to €40** | **about €170 to €320** |
| Revenue at €10 a seat (yearly plan) | €500 | €5,000 | €50,000 |

**Price** [I]: keep `PAID-FEATURES.md`'s Team plan: **€10 a seat a month billed yearly, €12 monthly, at least 2
seats**, as Linear Basic ($10). Three changes to put to Jefsev (T6):

- **Prices without VAT for Team**: Team is bought by companies, so the price is shown without VAT, a VAT number is asked
  for, and an EU business outside Spain is reverse-charged. Personal's prices stay with VAT, as HC-11 set them.
- **Viewers free**, up to 10 a workspace: a client's lead or a manager who only looks costs the server nearly nothing,
  and makes the workspace worth more to the payer.
- **A seat includes Personal**: a member with a seat gets Cloud Backup (25 GB a seat, pooled, as `PAID-FEATURES.md`
  plans) and Hersir on your other devices, so nobody pays twice.

**How it fits the plans** [I]: one Stripe subscription per workspace with the seats as its quantity (Cashier, as the
server already uses); the owner pays. The entitlement each member's Hersir reads gets the plan of the best place it
comes from: `plan: "team"` with `features: ["backup", "remote", "workspaces"]` while any of the account's workspaces is
paid, else Personal's. Lapse as Personal's (P decision 8 and P7): a lapsed workspace turns read-only for 60 days, for
everyone, then its shared projects are deleted from the server after the emails; each member's copy and their own
projects stay.

### 3.11 Question 11: the web version of the desktop app

**What it is** [I, from the Coordinator's note; the build V]: app.hersir.dev is already the desktop's own screens in a
browser: `npm run build:web` builds the same `src/` with its own entry (`web.html`, `src/web/*`), and every screen talks
through `invoke` in `src/api.ts`, which the web build answers from a host over the relay, as the browser mode answers
from fixtures (P 2.5, `src/web/WebApp.tsx:1-12`). Today it shows only the chat. For Teams it becomes **the web version
of the desktop app for a team**, with three kinds of place:

| Place | Answered by | Phase |
|---|---|---|
| Your account: plan and billing, your computers and devices | cloud.hersir.dev's API (moved from its Livewire account page, below) | 1 |
| A workspace: home, members and invites, roles, audit log, plan and seats | the API | 1 |
| A workspace's shared projects: the board, a card, comments, activity, run summaries | the API, through a **cloud adapter** behind `invoke` that answers the board's own commands (`list_tasks`, `get_task`, `list_comments`, `task_activity`, then `move_task`, `update_task`, `add_comment` …) from the workspace's rows, so `Board.tsx` and the card's page work unchanged | 2 (read), 3 (write) |
| The Chief's chat with one of your own computers | that computer, over the relay, end to end (as today) | built |

**What it never does**: run an agent (there is no CLI in a browser), open the Editor, a terminal or a folder, change a
computer's settings, agents or tools. Those places say "Open this on a computer", as they do now.

**Jefsev's decision of 18 December, applied** [I]: app.hersir.dev is the one place for people; the API and sign-in stay
on cloud.hersir.dev.

- **Moves to app.hersir.dev**: the account page that HC built in Livewire (plan, Subscribe, Manage billing, Withdraw,
  storage, backups, computers and devices), and every Teams page. Stripe's Checkout and customer portal open from
  app.hersir.dev through two API calls that answer Stripe's links (`POST /api/v1/billing/checkout`,
  `POST /api/v1/billing/portal`), and come back to app.hersir.dev.
- **Stays on cloud.hersir.dev**: sign-up, sign-in, email verification, two-factor set-up and its codes, password reset
  and change, Delete account (it asks for the password and a code, so it belongs with sign-in), OAuth's authorize page,
  the well-known documents, the API, Reverb and Stripe's webhook. app.hersir.dev links there for each.
- **Emails** link to app.hersir.dev for an invite, a workspace or the plan, and to cloud.hersir.dev for an email to
  verify or a password to reset.
- **The order**: the account page moves in phase 1 with the workspace pages, so app.hersir.dev is the one place from
  the first Teams release, and the Livewire account page then only sends you there.

### 3.12 Question 12: using Teams without the desktop app

**Yes, for everything except running agents** [I]. Someone who never installs Hersir signs in on app.hersir.dev and,
by role:

- a **viewer** reads the shared projects' boards, cards, comments, activity and run summaries;
- a **member** also plans: makes, edits, moves and comments on cards, and assigns them, also to themselves;
- an **admin** or **owner** also runs the workspace: members, invites, roles, the audit log, and the owner the plan.

**What needs a computer with Hersir**: taking a card so agents work on it, the agents themselves, their logs and the
Chief's chat. A member without a computer assigns the card to a teammate who has one; once Cloud Agents exist, a card
can go to a runner instead (3.8). So a project manager, a designer who reviews, or a client's lead needs only the web
app, and the developers run the cards on their own computers.

## 4. Options

Three ways to build shared workspaces [I; sizes in agent-days for phases 1 to 3, HT and HC together, as in P].

| | A. A team host over Remote | **B. Shared projects on Hersir Cloud, with copies** (recommended) | C. End-to-end shared projects, a key per workspace |
|---|---|---|---|
| What it is | the project's computer (or a headless Hersir on a server) is the team's host; other people's computers and web apps pair with it as devices, each with a role; the host runs everything and keeps the log; nothing is copied | 3.0: the server holds the true copy of each shared project's board; members' Hersirs keep copies and run the cards they took | B's flow, but every change is sealed with a workspace key that each member's devices hold (Bitwarden's model, or MLS); the server only orders ciphertext |
| What the server reads | nothing (Noise, as Remote) | the shared board, not code, logs or secrets | ciphertext, sizes, times, who sends |
| The board while the project's computer is off | gone: "PC is offline" for the whole team | there | there |
| Who enforces roles | the host | the server, on every change | each member's Hersir, from a signed list of members; the server can only check who may write to the workspace at all |
| The audit log | the host's; one computer can rewrite it | the server's, hash-chained, with heads members' Hersirs keep | built by each Hersir from signed changes; the server logs only metadata |
| app.hersir.dev's board | through the host, while it is on | the API | the web app holds the workspace's key and decrypts in the browser |
| Removing a member | unpair | refused at the next call | refused, plus a new workspace key for the rest; what they had stays readable to them |
| Members take cards on their own computer | needs a new protocol in which one host's card runs on another computer | the copy, and a claim on the server | the copy, and a claim |
| Cloud Agents later | the host is a server | a runner reads the server | a runner must hold the workspace key |
| Libraries | none new | none new; the Laravel kit's team code as a pattern (MIT) | OpenMLS (MIT, 0.9.2; its browser target unsupported) or a key sharing of our own |
| Risks | the team's board is one computer's uptime; pairing across accounts; Remote's allowlist turns into a permission system | the server holds a readable board (a breach is the customer's to report); the shared schema drifts between versions (7) | key distribution and recovery when the only admin loses their devices; a weaker audit log; the web app holding the key; search in the browser |
| Size | about 25 to 35 | **about 45 to 60** | about 70 to 95 |

**Recommended: B.** It is the only option that gives everything the card asks for at once: a board that is there when
any one computer is off, roles a server enforces, an audit log the server keeps and members can check, a web board that
needs no key, and a straight path to Cloud Agents. Its cost is decision 1's principle for this one kind of data: the
server can read a shared project's board, never more (3.6). A is the cheapest and keeps everything end to end, and stays
the right tool for one person's computers; it fails the team the day the host sleeps. C keeps the principle at about
half again the work, and moves roles and the audit log onto members' computers, where an owner can't prove to anyone
what happened.

## 5. The design (option B)

### 5.1 The screens

They use the existing components and tokens (`design/tokens.json`, `design/README.md`'s islands on a background): a
role is a plain chip, a status gets its dot, gold `--needs` only where you are needed (a card waiting for your
**Take**), teal `--live` only for an agent working now (a teammate's run included). Words in sentence case; no Inbox,
New task or New chat. The names below are fictional.

**On app.hersir.dev** (phase 1 and 2):

```
 ┌──────────────────┐ ┌──────────────────────────────────────────────────────────────────┐
 │ Yotech        ▾  │ │ Members                                              [Invite]    │
 │  ● HT            │ │ Ana Ruiz      Owner           PC, MacBook                       │
 │  ● GA            │ │ Ben Smit      Member ▾        MacBook                    ⋯      │
 │  Members         │ │ cas@…         Viewer · invited, until 25 Dec            ⋯      │
 │  Audit log       │ │                                                                  │
 │  Plan            │ │ 2 of 5 seats used · Team, yearly                [Plan and seats] │
 │ ──────────────── │ └──────────────────────────────────────────────────────────────────┘
 │ Your computers   │
 │  PC ●  Chat      │  the switcher holds workspaces and your own computers (Remote)
 └──────────────────┘

 Audit log                                                   [Last 30 days ▾] [Export CSV]
 18 Dec 14:02   Ana (PC)        removed a member     Ben Smit
 18 Dec 13:41   Ben (MacBook)   started a run        HT-12 · Frontend · Claude Code
 18 Dec 13:40   Ben (MacBook)   took a card          HT-12
 Checked up to 18 Dec, 4,812 events.
```

The board and a card are the desktop's own (`Board.tsx`, the card's page), read-only in phase 2 (no drag, no buttons
that write), with each card's assignee as a member's avatar and a teammate's running agent as a teal dot with
"Frontend for Ben".

**In the desktop app** (phase 2 and 3):

```
 Projects                     Share HT with a workspace
  ● EUQR                       Workspace   [Yotech ▾]
  ● GA                         Goes up: the project's name and key, its columns, cards, comments, labels
 Yotech                          and short summaries of runs.
  ● HT   shared                Stays here: the code, the folder and its setup commands, run logs, chats,
                                 Memory, agents and every key.
                                                                         [Cancel]  [Share]

 Open Yotech's HT on this computer                    HT-12  Sign-in page
 Folder   [~/code/hersir ▾]  github.com/yotech/…       Assigned to you by Ana      [Take]
 Its columns here:                                     Your agents start it on this computer.
   To do     → [Frontend ▾]   Testing → [QA ▾]
   Review    → nobody                                  Taken by Ben on MacBook · Frontend · 12 min ●
                                     [Cancel] [Open]
```

- **Settings → Hersir Cloud → Workspaces**: the account's workspaces with your role, **Open on this computer** or
  **Close on this computer**, and a link to app.hersir.dev for the rest.
- **A shared project** sits in the sidebar under its workspace's name; **Share with a workspace** is in a project's menu
  (phase 2, on the computer it lives on).
- **A card of a shared project**: the assignee picker lists the workspace's members; **Take** (gold only while the card
  waits for you); "Taken by Ben on MacBook"; who wrote and last changed the text.
- **The sidebar's foot**: "Offline: 3 changes wait to be sent", and the refused ones with **Try again** and **Drop**
  (3.3).

**What Teams needs from the design cards that aren't this one's** (app.hersir.dev's design and the PWA's new design)
[I]: a shell with a sidebar for places beyond the chat, at desktop and phone widths; one switcher for workspaces and
your own computers; the board and card at a browser's width (and the board read-only on a phone); the account pages in
Hersir's style, as they move from cloud.hersir.dev's Livewire; and the hand-over to cloud.hersir.dev's sign-in and back.

### 5.2 The data

**On the server** (HC migrations) [I]:

```
workspaces          (id, name, created_by, status, read_only_until, stripe_subscription_id, created_at, deleted_at)
workspace_members   (workspace_id, user_id, member_id UNIQUE,            -- member_id: the actor id in every copy
                     role CHECK (owner|admin|member|viewer), name, handle, joined_at, removed_at)
workspace_invites   (id, workspace_id, email, role, token_hash, invited_by, expires_at, accepted_at, withdrawn_at)
workspace_devices   (workspace_id, device_id, user_id, opened_at, closed_at)   -- the computers that hold a copy
shared_projects     (id = the app's projects.id, workspace_id, key, shared_by, next_task_number, created_at, stopped_at)
shared_rows         (workspace_id, tbl, row_id, project_id, version, body JSON, seq, deleted_at)  -- the true copy
ws_changes          (workspace_id, seq, id UNIQUE, device_id, member_id, agent, tbl, row_id, op, cols JSON, created_at)
claims              (workspace_id, task_id, member_id, device_id, run_id, expires_at)
audit_events        (workspace_id, seq, id, at, member_id, device_id, kind, target_type, target_id, details JSON,
                     ip, hash)                                          -- ip cleared after 30 days
audit_heads         (workspace_id, day, seq, hash, sig)
```

- **The rows are kept as JSON with the fields the sharing schema names**, so the server never needs Hersir's own schema:
  it reads only a project id, a column id, an assignee and a version for its checks [I]. Run summaries are one more
  shared table (`run_summaries`).
- **`ws_changes` keeps 90 days**; a computer away longer gets `410 too_old` and downloads its projects' rows again.
- **The sharing schema** is one JSON file in this repository (its tables, fields, which roles may write each, and a
  version), which the core turns into its triggers and the server copies into its config; a test on each side pins the
  version and the file's hash, so the two can't drift unseen.

**In the app** (one migration, the next free number when the phase 2 card is built, after `0033_batches.sql`;
`SCHEMA_VERSION` goes up with it) [I]:

```sql
CREATE TABLE cloud_workspaces (id TEXT PRIMARY KEY, name TEXT NOT NULL, role TEXT NOT NULL, member_id TEXT NOT NULL,
                               opened_at INTEGER NOT NULL, last_seq INTEGER NOT NULL DEFAULT 0, sharing_version INTEGER NOT NULL) STRICT;
CREATE TABLE cloud_projects   (project_id TEXT PRIMARY KEY REFERENCES projects(id), workspace_id TEXT NOT NULL,
                               mode TEXT NOT NULL CHECK (mode IN ('host','copy')), opened_at INTEGER NOT NULL) STRICT;
CREATE TABLE cloud_members    (member_id TEXT PRIMARY KEY, workspace_id TEXT NOT NULL, actor_id TEXT NOT NULL REFERENCES actors(id),
                               role TEXT NOT NULL, is_you INTEGER NOT NULL DEFAULT 0) STRICT;
CREATE TABLE cloud_outbox     (seq INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE, workspace_id TEXT NOT NULL, tbl TEXT NOT NULL,
                               row_id TEXT NOT NULL, op TEXT NOT NULL, cols_json TEXT, base_version INTEGER,
                               created_at INTEGER NOT NULL, sent_at INTEGER, refused_json TEXT) STRICT;
CREATE TABLE cloud_audit_heads(workspace_id TEXT NOT NULL, day TEXT NOT NULL, seq INTEGER NOT NULL, hash TEXT NOT NULL,
                               sig TEXT NOT NULL, PRIMARY KEY (workspace_id, day)) STRICT;
```

- These are this computer's own tables: never shared, kept across a restore as `remote_*` are (`0026_remote.sql`).
- **The triggers** are made from the sharing schema at start, one per shared table, and add to `cloud_outbox` only for
  rows of a project in `cloud_projects`, only the listed fields, and only while capture is on (it is off while Hersir
  applies the server's changes). No column is dropped (A8 of the plan).
- **Members are actors**: each member becomes a person actor with `id = member_id` on every copy, so a card's assignee
  is the same id everywhere; `is_you` links your own, and `you_id` (`docs/remote.md`, *You on another computer*) treats
  your local person and your member actor as you.

### 5.3 Contracts

**Hersir Cloud's API** (`https://cloud.hersir.dev/api/v1`, PROTOCOL.md's error form `{ error, message }`; the
computer's token or the web app's) [I]. Admin calls marked † need `code` (the authenticator's code) in the body.

| Call | Who | Body → answer | Phase |
|---|---|---|---|
| `GET /workspaces` | any account | → `[{ id, name, role, member_id, seats, status }]` | 1 |
| `POST /workspaces` | any account | `{ name }` → the workspace; the caller is its owner | 1 |
| `PATCH /workspaces/{ws}` | owner, admin | `{ name }` | 1 |
| `DELETE /workspaces/{ws}` † | owner | `{ code }` | 1 |
| `GET /workspaces/{ws}/members` | every role | → `[{ member_id, name, email, role, joined_at, devices: [{ name, last_seen_at }] }]` | 1 |
| `PATCH /workspaces/{ws}/members/{member_id}` † | owner, admin (owner for owners) | `{ role, code }` | 1 |
| `DELETE /workspaces/{ws}/members/{member_id}` † | owner, admin; or yourself (leave, no code) | `{ code, reassign_to? }` | 1 |
| `POST /workspaces/{ws}/invites` | owner, admin | `{ email, role }` → `{ id, email, role, expires_at }` | 1 |
| `GET /workspaces/{ws}/invites`, `DELETE /workspaces/{ws}/invites/{id}` | owner, admin | | 1 |
| `POST /invites/accept` | the invited account | `{ token }` → the workspace | 1 |
| `GET /workspaces/{ws}/audit?before=<seq>&limit=100` | owner, admin | → `{ events: [{ seq, at, member, device, kind, target_type, target_id, details, hash }], head: { day, seq, hash, sig } }` | 1 |
| `POST /workspaces/{ws}/audit/export` † | owner, admin | `{ from, to, code }` → CSV | 1 |
| `GET /workspaces/{ws}/audit/heads?since=<day>` | owner, admin | → `[{ day, seq, hash, sig }]` | 1 |
| `POST /billing/checkout`, `POST /billing/portal` | the account; a workspace's owner with `{ workspace_id, seats }` | → `{ url }` | 1 |
| `POST /workspaces/{ws}/devices`, `DELETE /workspaces/{ws}/devices/{device_id}` | every role | open or close the workspace on this computer | 2 |
| `POST /workspaces/{ws}/projects` | member and up | `{ project_id, key, sharing_version, rows: { <tbl>: [ … ] } }` → `{ seq }`; `409 exists` when the key is taken in the workspace | 2 |
| `DELETE /workspaces/{ws}/projects/{project_id}` | the sharer, owner, admin | stop sharing | 2 |
| `GET /workspaces/{ws}/projects/{project_id}/rows` | every role | → `{ seq, rows: { <tbl>: [ … ] } }` | 2 |
| `POST /workspaces/{ws}/changes` | phase 2: the project's own computer; phase 3: member and up | `{ device_id, sharing_version, changes: [{ id, tbl, row_id, op, cols, base_version }] }` → `{ accepted: [{ id, seq, version, identifier? }], refused: [{ id, error, message, row }] }` | 2, 3 |
| `GET /workspaces/{ws}/changes?after=<seq>&limit=500` | every role | → `{ changes: [{ seq, id, member_id, agent, tbl, row_id, op, cols }], last_seq }`; `410 too_old` | 2 |
| `POST /workspaces/{ws}/claims` | member and up | `{ task_id, run_id, device_id }` → `{ expires_at }`; `409 claimed` with `{ member_id, device_name, expires_at }` | 3 |
| `PUT /workspaces/{ws}/claims/{task_id}`, `DELETE …/claims/{task_id}` | the claim's computer | renew (30 minutes), release | 3 |

New errors: `403 role` ("Your role in Yotech can't do this."), `403 not_member`, `403 code_required`, `409 version`
(the base version is old; with the row as it is now), `409 deleted`, `409 claimed` (reused; PROTOCOL.md has it unused
since Round 2), `410 too_old`, `426 update_hersir` (a sharing version the server no longer takes; already listed as
"later").

**Reverb** [I]: `private-workspace.<ws>`, which an active member's computer or web app may join (checked in
`routes/channels.php`, as the others are): `ws.changed { seq }`, `members.changed {}`, `claim.changed { task_id }`.
On `private-account.<user>`: `workspaces.changed {}` and `member.removed { workspace_id }`.

**The app's commands** (`src/api.ts`, Tauri commands in `src-tauri/src/cloud.rs` or a `workspaces.rs` beside it; each
goes on `ALLOWED` or `HOST_ONLY` in `src-tauri/src/remote/dispatch.rs` as `AGENTS.md` asks) [I]:

```ts
type WorkspaceRole = "owner" | "admin" | "member" | "viewer";
type Workspace = { id: string; name: string; role: WorkspaceRole; memberId: string; openHere: boolean };
type SharedProject = { projectId: string; workspaceId: string; mode: "host" | "copy" };
type Member = { memberId: string; actorId: string; name: string; role: WorkspaceRole; isYou: boolean };
type CardClaim = { taskId: string; memberId: string; memberName: string; deviceName: string; expiresAt: number; isYours: boolean };
type OutboxItem = { id: string; what: string; at: number; refused: string | null };

workspaces(): Promise<Workspace[]>                                   // ALLOWED
workspaceOpen(workspaceId: string): Promise<void>                    // HOST_ONLY: it downloads data to this computer
workspaceClose(workspaceId: string): Promise<void>                   // HOST_ONLY
shareProject(projectId: string, workspaceId: string): Promise<void>  // HOST_ONLY: it sends data off this computer
unshareProject(projectId: string): Promise<void>                     // HOST_ONLY
openSharedProject(workspaceId: string, projectId: string, folder: string, columns: Record<string, string[]>): Promise<void>  // HOST_ONLY (phase 3)
sharedProjects(): Promise<SharedProject[]>                           // ALLOWED
members(workspaceId: string): Promise<Member[]>                      // ALLOWED
takeCard(taskId: string): Promise<CardClaim>                         // ALLOWED, like Run (phase 3)
releaseCard(taskId: string): Promise<void>                           // ALLOWED (phase 3)
cardClaim(taskId: string): Promise<CardClaim | null>                 // ALLOWED (phase 3)
outbox(): Promise<OutboxItem[]>                                      // ALLOWED
outboxRetry(id: string): Promise<void>; outboxDrop(id: string): Promise<void>   // ALLOWED
// events: "workspaces-changed", "outbox-changed", "claims-changed"; rows of shared projects keep using "rows-changed"
```

### 5.4 Security and privacy

3.4 to 3.7 hold the detail. In short [I]: 2FA for every member and the code again for admin actions; roles checked by
the server on every call and every change; an allowlist of shared fields with a test, Remote's host-only fields never
shared, and a secret check on outgoing text; no new key, and the one-person plan's keys unchanged; a hash-chained audit
log with signed heads members keep; app.hersir.dev still only a signed release's files; a card runs only after its
member took it, on their computer, under their permission modes. The server's privacy notice and DPA name the
workspace's data as processed for the customer (3.5).

### 5.5 How it is tested

- **The server (Pest)**: every call of 5.3 with its errors and each role; a removed member refused at once; the
  sharing schema's checks (a field not on the list, a column of another project, an assignee who isn't a member);
  version conflicts; claims racing (two computers, one wins); the hash chain, its daily head and its checkpoint after a
  year (fake clock); IP addresses cleared after 30 days; invites expiring.
- **The core, without a network**: two or three copies against a fake server in `crates/gizai-cloud-client`'s fake (as
  `fake.rs` and `fake_relay.rs` do today): random edits, moves and deletes on each, delivered with drops, duplicates,
  reorders, an offline stretch and a server that went back; all copies end equal to the server's; nothing refused is
  lost from the outbox's list; no row of a project that isn't shared, and no field off the list, is ever sent (a test
  reads what the fake server got); the test that every table and column is on one of the two lists.
- **The app**: two Hersirs with their own data folders and fake keychains (`HERSIR_DATA_DIR`, `HERSIR_FAKE_KEYCHAIN`,
  as `docs/remote.md`, *Two Hersirs on one computer*), sharing, opening, taking (one wins), a run's summary reaching the
  other, a removal wiping the copy; the fake CLIs only.
- **The web app**: Playwright in Chromium and WebKit against the local server: invite and accept, roles, the audit
  log and its export, the read-only board, then the writable one.

### 5.6 What is left out

Files on shared cards; shared docs and Memory; a run's log for teammates; private projects inside a workspace; guests
per project and *Share with a client*; SSO and SCIM (Business); a workspace's own Chief (each member keeps their own,
acting on their own cards, 6); moving a shared project back to one computer with its history (stop sharing keeps every
copy as it is); Cloud Agents (phase 4).
