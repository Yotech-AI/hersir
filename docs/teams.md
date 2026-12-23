# Hersir Cloud Teams: the sharing schema

A project shared with a Hersir Cloud workspace sends only what `crates/gizai-core/sharing-schema.json` lists under
`shared`: the project's own row (name, key, colour, status, goal, its client's name, the repository's link and main
branch), its columns, cards, comments, labels, the cards each builds on, batches and run summaries, each table with the
roles (`owner`, `admin`, `member`) that may add, change or delete its rows; a viewer never writes. Every other table and
column of the database is on `local` and never leaves the computer: the project's folder, `.env` and worktree copies,
install, setup and preview commands, which agents work a column and whether it starts cards by itself, runs, chats,
Memory, docs, files, clients' details and Remote's host-only fields. A table's `project` says which project a row is in:
a column, a path forward like `task_id→tasks.project_id`, or a path back like `team_id←projects.team_id` (the projects
that point at the row). A key of several columns is written `task_id,label_id`. Hersir Cloud copies the file and pins
its SHA-256, which is in `crates/gizai-core/sharing-schema.sha256`, so any change to the file raises its `version` and
writes the new hash in the same change. A new column of the database is on neither list until a card puts it on one,
and a test fails until then: put it on `local`, or on `shared` in a reviewed card. `gizai_core::sharing::SharingSchema`
reads the file; the research behind it is `docs/research/hersir-cloud-teams.md`, sections 3.1, 3.2 and 5.2.

## Hersir Cloud's contract, and the fake (HT-186)

`PROTOCOL.md` of hersir-cloud (*Workspaces*, *Billing*, *The entitlement*) is the contract for every Teams call, field, error
and event. The web app and the desktop follow it, and the fake Hersir Cloud (`crates/gizai-cloud-client/src/fake_workspaces.rs`)
answers as the server does, sentence for sentence; what it doesn't play is at the top of that file. A change of a call goes
into `PROTOCOL.md` first, then into the client and the fake in one card.

- **Refusals**: an invite that doesn't work, whatever the reason, is `404 not_found`; no free seat and a workspace whose plan
  ended are `402 plan_required`; the last owner's role or leaving is `422 invalid`. The screens show its sentence.
- **A workspace's plan**: `active` with 0 seats is a workspace without a plan yet, `read_only` one whose plan ended less than
  60 days ago (read, not changed: the changes wait in the outbox), `lapsed` one after that. A failed payment stays `active`;
  the account's entitlement says `past_due`. Stripe comes back to `/w/<id>/plan?checkout=…` and `/account?checkout=…`.
- **The audit log's check** (`src/web/teams/audit.ts`): each event's hash is SHA-256 of the hash before it (64 zeros first)
  and the event's canonical JSON (keys sorted, no spaces) of `seq`, `id`, `workspace_id`, `at`, `member_id`, `device_id`,
  `kind`, `target_type`, `target_id` and `details`. After a year the server deletes the oldest events and gives a `checkpoint
  { seq, hash }`, where the check starts then. A head `{ day, seq, hash, sig }` is signed the night after its day; it carries
  no key: the public key is built in with `VITE_HERSIR_AUDIT_KEY` (`HERSIR_WEB_AUDIT_KEY` of the repository,
  `docs/RELEASING.md`). Without it the page checks the chain and says the signature can't be checked here yet.
- **Trying it on the real server**: run hersir-cloud on this computer with `HERSIR_TEAMS=true`, a key from `php artisan
  hersir:audit-key` and one from `php artisan hersir:entitlement-key --generate`; `php artisan hersir:comp --workspace=<id>
  --seats=3` gives a workspace its plan, `php artisan audit:sign-heads --day=<day>` signs a day. A debug build of Hersir goes
  there with `HERSIR_CLOUD_URL`, `HERSIR_CLOUD_CLIENT_ID` and `HERSIR_CLOUD_ENTITLEMENT_KEY`.

## Sharing a project from this computer (phase 2, HT-136)

On the computer a project lives on, **Share with a workspace** (the project's page) sends its board to a Hersir Cloud
workspace and keeps it current; only that computer writes. Settings → Hersir Cloud → **Workspaces** lists the account's
workspaces with your role, and opens or closes one on this computer. Both show only when `TEAMS_ON`
(`src/lib/teams.ts`): `VITE_HERSIR_TEAMS=1`, which tests (`vitest.config.ts`), `npm run dev` (`vite.config.ts`) and
`scripts/ui-test.sh`'s build (`scripts/app-ready.sh`) set and a release build doesn't.

- **The tables** (migration `0034_teams.sql`): `cloud_workspaces` (the workspaces open here), `cloud_projects` (`host`
  for a project shared from here), `cloud_members`, `cloud_outbox`, `cloud_audit_heads` and `run_summaries`. The
  `cloud_*` tables are this computer's own: on `local`, and kept across a restore (`scope::THIS_COMPUTER_TABLES`).
  `run_summaries` is on `shared`.
- **Capture** (`gizai_core::cloud_share`): at start, TEMP triggers on the writer's connection, made from the schema, add
  each change of a shared project's rows to `cloud_outbox` in the write's own transaction: an insert with every listed
  column, an update with the fields that changed and the row's version before it, a delete; a row that moves out of a
  shared project is deleted there, one that moves in goes whole. A label, a client or the columns, which a shared row
  reaches backwards, go whole before the row that comes to point at them. Nothing of another project and no column off
  the list is ever captured.
- **The secret check** (`cloud_share::looks_secret`): private keys, `sk-ant-` and other API keys, GitHub and AWS keys,
  and `.env` lines with long random values. A change or a shared row whose text matches never leaves: it stays in the
  outbox, refused with "This comment looks like it holds a secret, so Hersir didn't share it. Edit it, or keep it on this
  computer." (a card, a run's summary or another change say so in their own words). Hersir Cloud checks again
  (`422 looks_secret`).
- **The sender** (`src-tauri/src/workspaces.rs`): the outbox goes in order, workspace by workspace, in pages of 500
  (`POST /workspaces/{ws}/changes`), on the ring (`ws.changed` on `private-workspace.<ws>`, which the doorbell joins for
  each open workspace), soon after a write that captured something, and every 30 seconds without either. A change
  Hersir Cloud refuses stays in `outbox()` with its reason, until **Try again** (an added row goes as it is now) or
  **Drop**. While the workspace's plan has ended (`402 plan_required`) its changes wait as they are, and the other
  workspaces' go. `member.removed` takes the workspace off this computer; its projects stay here, no longer shared.
- **Run summaries**: a run of a shared card keeps its `run_summaries` row up to date when it starts, gets its last
  commit and ends: the agent, your member id, this computer's name, the CLI and model, the times, status and outcome, the
  first 2,000 characters of its summary, its branch, pull request and last commit. Never its log, tool calls or diff.
- **The commands** (`src/api.ts`): `workspaces`, `sharedProjects`, `outbox`, `outboxRetry` and `outboxDrop` are on
  `ALLOWED`; `workspaceOpen`, `workspaceClose`, `shareProject` and `unshareProject` on `HOST_ONLY`. Events:
  `workspaces-changed` and `outbox-changed`; the rows keep using `rows-changed`.
- **The fake Hersir Cloud** (`crates/gizai-cloud-client/src/fake_workspaces.rs`) answers the phase 1 `GET /workspaces`
  and the phase 2 calls with the contract's errors and Reverb events; `add_workspace`, `add_member`, `set_role`,
  `remove_member`, `set_sharing_versions`, `forget_changes` and `touch_row` set a test up, and `workspace_received`,
  `workspace_rows` and `workspace_changes` show what a computer sent.

## The read-only board on app.hersir.dev (phase 2, HT-138)

Every member and viewer sees a workspace's shared projects on app.hersir.dev, read-only, the same for every role: the
desktop's own board (`components/Board.tsx`, `readOnly`) and card page (`pages/TaskPage.tsx`, `shared`), with members as
assignees, run summaries (a teammate's agent at work is the teal dot with "Frontend for Ben") and the card's activity (its
comments, and what changed on it while the page was open). Nothing that writes shows; under the board: "Read-only for now.
Cards change on the computers that share them." On a phone, HT-153's board and card page show the same, without the text
box. Only with `TEAMS_ON`.

- **The addresses** (`src/web/teams/route.ts`): `#/ws/<id>/board`, `#/ws/<id>/board/<project id>` and
  `#/ws/<id>/card/<KEY-n>`. The workspace's side, its Overview and the phone's side menu list its shared projects.
- **The cloud adapter** (`src/web/teams/cloud.ts`, `cloudRows.ts`): while a workspace's board or card shows, the web
  build's `invoke` answers the board's and card's reads (`list_tasks`, `get_task`, `get_team`, `list_comments`,
  `task_activity`, `list_runs`, `live_runs` …) from the workspace's rows, never from your computer, and refuses what
  would change a card, a comment, a label, a run or a pull request. The rows come from `GET
  …/projects/{project_id}/rows` and stay current from `GET …/changes?after=<seq>`: on `ws.changed`, every 30 seconds
  while Reverb can't be reached, and once at each reconnect; `410 too_old` loads the rows again.
- **Which projects a workspace shares**: `GET /workspaces/{ws}/projects` → `[{ project_id, key, shared_by, created_at }]`, read
  at first, with the rows. After it the feed says it: a share is a `shared_projects` insert, a stop a `shared_projects`
  delete. While nothing is shared the feed isn't read.
- **The fake Hersir Cloud** answers that call. The web harness (`src-tauri/examples/web_host.rs`) plays the sharing
  computer on its control port: `/teams/share`, `/teams/change`, `/teams/unshare`, `/teams/forget`, `/teams/ring` and
  `GET /teams/feed`.

## A shared project on a member's computer (phase 3, HT-139)

A member opens a workspace's shared project on their own computer, and it works there like any project, also offline.
This is the first half of phase 3: copies and writes. Take, claims and the dispatcher's, board check's and
Coordinator's rules are HT-e's second half (HT-140, below).

- **Open on this computer** (`openSharedProject`, `HOST_ONLY`): the workspace opens here first if it isn't, its members
  are read, the project's rows come down (`GET …/projects/{id}/rows`) and become a copy (`cloud_projects` mode `copy`)
  with the member's folder (their clone of its repository) and their agents on its columns, then the changes after
  them. A project of this computer with the same key refuses it: "You already have a project HT on this computer.
  Rename it to open the workspace's HT here." (risk 7).
- **Applying** (`gizai_core::cloud_copy`): Hersir Cloud's changes are read on the ring and every 30 seconds, and written
  here with capture off, on a copy and on the computer that shared the project alike. A field with a change of this
  computer still waiting keeps this computer's value. A shared card's `version` is Hersir Cloud's: the one its rows give, and
  one more with each change of the card in the feed; a write here leaves it. A change of a description or of the acceptance
  criteria says which version it was based on (`base_version`, `cloud_share::set_bases`), every other change nothing.
  `410 too_old` loads each shared project's rows again.
- **No longer shared**: a `shared_projects` delete in the feed takes the copy off a member's computer (their branches and
  worktrees stay); the computer the project lives on keeps it. A `404 not_found` alone never does: the server answers it for
  everything while Teams is off there, so the copy goes only once the workspace's list doesn't have the project either.
- **Members are actors** (`members`, `ALLOWED`): each member is a person actor with `id = member_id` on every copy, read
  when the workspace opens, at `members.changed`, at each reconnect and daily; `isYou` marks yours. A change going up
  names your member actor where it named you on this computer, here too, so a card's assignee is the same id everywhere;
  an agent as assignee stays on this computer (Hersir Cloud takes members only, and gets none); the Inbox counts a card
  assigned to your member actor as yours.
- **Writes** go through the outbox as the sharing computer's do. A card made in a shared project, on the sharing
  computer too, is `HT-?` until Hersir Cloud gives its number (`HT-?2`, `HT-?3` while more wait on one computer), and no
  run starts on it before. A number Hersir Cloud gave raises the project's next number here, so the cards of a project
  that is no longer shared go on from there; its cards still waiting get this computer's numbers then. A refused
  change goes back to the server's row (the refusal's `row`, else the project's rows) and stays in `outbox()` with its
  line: Hersir Cloud's own sentence for a conflict, a delete, a role or a removal, else "Not sent: … Your change is
  kept here."; **Try again** makes a row the server never took here again.
- **A removal** (`member.removed`, a `403 not_member` from any call, or the workspace no longer listed) wipes the
  workspace from this computer: its copies, members, outbox and audit heads. Closing a workspace here takes its copies
  too. Projects this computer shared stay, no longer shared.
- **Daily**: each shared project's rows against Hersir Cloud's, row by row (the contract's rows carry no version, so
  each row's fields are compared); when they differ, the project is loaded again from Hersir Cloud's copy. The audit
  log's signed heads are kept for owners and admins (`cloud_audit_heads`).
- **The fake Hersir Cloud**: every member's computer writes, by the role's `write` lists of `sharing-schema.json` (a member
  deletes only the cards they made); a change is refused `version` when another one changed the same long text after its
  base, and `deleted` ("HT-12 was deleted by Ana."); card numbers are the server's. `set_member_name`, `add_audit_head`,
  `sign_audit_head`, `prune_audit` and `set_row_field` set a test up. The log has no signed head until one of them signs it,
  as before the server's first night.
- **The web app's calls (HT-137)**, in the same fake: workspaces, members, invites, the audit log with its export, and
  `POST /billing/checkout` and `/billing/portal` with Stripe's pages played by the fake. Admin calls need the authenticator's
  code (`WEB_CODE`): `403 code_required` without it or with a wrong one, `429 slow_down` after five wrong ones. `WEB_CODE`
  may be used again unless a test asks for the server's rule (`codes_work_once`). `add_workspace_with`, `join`, `invite`,
  `expire_invite`, `set_workspace_plan` and `tamper_audit_event` set a test up; the web harness
  (`src-tauri/examples/web_host.rs`) has them on its control port under `/teams/…`.

## Take and claims: only the computer that took a shared card runs it (phase 3, HT-140)

The second half of phase 3, by research 3.3 and phase 3's rules that keep five Hersirs from acting on one card. A card of a
shared project is this computer's to work on when it took the card, or when the card was made here for you (by you, your
Chief, your Coordinator or your agents, and not assigned to another member) and no other computer's claim says otherwise
(`gizai_core::cloud_claims::mine`). What this computer knows of each shared card's claim is kept in the settings
(`cloud_claims`, by card), never shared; there is no migration.

- **Take** (`takeCard`, `ALLOWED` like Run): this computer claims the card on Hersir Cloud (`POST
  /workspaces/{ws}/claims` with no run, which hersir-cloud takes since HC-29). Of two takes at once exactly one wins;
  the other gets "Taken by Ana on PC" ("Taken by you on PC" for your own member on another computer) and its agents,
  Chief and Coordinator leave the card. A card someone else assigned to you waits for your Take; one you assign to
  yourself in Hersir is taken at once, as soon as Hersir Cloud took that change (`claims::after_sent`). A card the Chief
  or a Coordinator makes in a shared project without an assignee is assigned to you. Offline or signed out, nothing is
  taken. **Release** (`releaseCard`, `ALLOWED`) lets it go here, and so does assigning it here to another member;
  refused while a run of it goes here. `cardClaim` (`ALLOWED`) says whose it is as this computer knows it, or null.
  Event: `claims-changed`, with the card's id (null for several).
- **Another computer's Take shows here** (HT-170): this computer reads Hersir Cloud's claims of each workspace open here
  (`GET /workspaces/{ws}/claims`, every role: `[{ task_id, member_id, device_name, expires_at }]`) at start, after a
  reconnect (its channel joined again), at once after every `claim.changed` (for the cards it names) and every 5 minutes
  (`RENEW_EVERY`), and when a shared project opens here (`claims::read`, `claims::read_due`). Another computer's claim of
  a card here is kept with its member, computer name and lease, so `cardClaim` and the card page say "Taken by Ben on
  Laptop", with no Run, and this computer's queue, board check, Chief and Coordinator leave the card, without a Take
  here. A claim no longer listed (released, or lapsed) is forgotten, and one whose lease ended is dropped. A card this
  computer took stays its own while its lease runs or a run's claim names it; once its lease ended here (its run's claim
  released, or a Take never run), another computer's listed claim replaces it. A card let go here that nobody holds stays
  let go. A listed claim is this computer's when it names your member and this computer's name. When the list can't be
  read after a `claim.changed`, another computer's claim of that card is forgotten, as before.
- **A claim before every run**: a shared card starts (Run, Continue, the queue, the Chief) only when it is this
  computer's and Hersir Cloud gives the claim now, before its worktree is made; the run's id goes with the claim once
  the run is recorded. A claim that still names a run that ended here (its release couldn't go) is released first.
  Offline: "HT-12 doesn't start: Hersir Cloud can't be reached, and a shared card starts only once Hersir Cloud gives
  this computer its claim." The claim of a live run is renewed every 5 minutes (HC-d's lease is 30), and at once after a
  reconnect or a `claim.changed` for it; it is released when the run ends, and the card stays taken here, so its next
  column's agent claims it again. A release that couldn't go is tried again at the next renewal.
- **Offline**: a run already going goes on. When Hersir Cloud says another computer holds the card now (its claim lapsed
  while this one was offline), the run stops if it still goes, its worktree and branch stay, and it says so: "Your run
  on HT-12 went on while you were offline, but Ben took the card. Its branch is kept."
- **The rules**: the queue starts only cards that are this computer's (`workflow::waiting_for`); the board check and the
  heartbeat see only those (`board::check`); the Chief's board check and a Coordinator (its turns, checks and looks at
  questions) act only on those, and Hersir refuses the rest ("HT-12 is a shared card this computer hasn't taken: read it,
  and leave it."); they read every card. Their prompts say so when a project is shared. The project's columns are the
  workspace's; whether a column starts its cards by itself, and which agents work it, stay each computer's own.
- **The fake Hersir Cloud** keeps claims with their 30-minute lease: `409 claimed` with `{ member_id, device_name,
  expires_at }`, renew and release for the claim's computer, `GET …/claims` with the live claims of the cards shared there
  (HT-170), `claim.changed { task_id }` and the audit events `claim.taken`, `claim.released` and `claim.expired` (when the
  server's `claims:expire` finds it: `expire_claims`); `lapse_claim` (no `claim.changed`: a lapse shows at the next read),
  `take_as`, `claim_of` and `workspace_claim_events` set a test up.

## Teams on screen (phase 3, HT-142)

What HT-134's design draws for phase 3, on the desktop and on app.hersir.dev. Only with `TEAMS_ON`; a viewer sees nothing
that writes, on either.

- **The desktop's store** (`src/lib/useTeams.ts`): the workspaces, the shared projects, the outbox, each open workspace's
  members and the projects it shares, and the claims of the cards on screen, read once and kept current from
  `workspaces-changed`, `outbox-changed`, `claims-changed` and `rows-changed` (actors).
- **The sidebar** (`components/teams/SidebarTeams.tsx`): a section per workspace open here, named after it, with its shared
  projects (shared from here or opened here); they leave Projects. A project the workspace shares that isn't here yet is a
  dim row with Open, which opens **Open on this computer** (`OpenSharedProject.tsx`): the folder with your clone (checked
  against the project's repository with `checkRepo`), one of your agents on each of its columns, and "You have a project GFW
  on this computer already" with Rename mine when the key is taken here. Its list comes from `workspaceProjects`
  (`ALLOWED`: `GET /workspaces/{ws}/projects` and each project's rows). The foot's line: "2 changes wait to be sent",
  "Offline: 3 changes wait to be sent" or "1 change not sent"; it opens the list, with Try again and Drop for a refused one.
- **A shared card** (`components/teams/SharedRun.tsx`, `Properties.tsx`): the Agent run says whose it is. Assigned to you
  and nobody holds it: "Assigned to you" with Take in gold, the one place gold shows on a card; nobody's: "Nobody has taken
  it" with Take; offline: "Take works once Hersir Cloud can be reached"; taken here: the usual Agent run with "Taken by you
  on PC" and Release; taken by you on another computer or by someone else: whose it is, and your agents leave it. A
  viewer reads whose it is and "You can only view Yotech's projects.". Properties has Taken by and Workspace, and the
  assignee picker lists the workspace's members ("A card you give someone waits for their Take."). Under the title: "Written
  by Lotte de Vries on 9 Dec · changed by Ana Ruiz 1 h ago", from the card's activity. The board tags a shared card
  "Waits for your Take" (gold edge) or "Taken by Ana on PC". A viewer's shared cards don't drag on the board, and Move
  all and Archive leave them out; their card page writes nothing.
- **Waiting for you** (`components/teams/AssignedToYou.tsx`): the shared cards someone assigned to you that nobody holds
  yet, a block per workspace ("Assigned to you", "2 cards in Yotech") with Take on each, above the other blocks.
- **Loading**: the store (`lib/useTeams.ts`) and the texts (`lib/teams.ts`) are in the start files; the sidebar's parts
  and Waiting for you's blocks load with `import()` once they show, so the start stays under `src/startChunks.test.ts`'s
  limit.
- **A description someone changed while you wrote** (`components/teams/Conflict.tsx`): Hersir Cloud refused yours
  (`version`); `cardConflict` (`ALLOWED`) gives the refused change and your text. Above the text: Hersir Cloud's sentence,
  both versions side by side, **Keep Ana's** (the refused change is dropped) and **Use mine** (your text is saved again on
  the version the card has now, and the refused change is dropped).
- **Settings → Hersir Cloud → Workspaces** and **Share with a workspace** in HT-134's final look: Open and Close on this
  computer ask first and say what happens; the list says when Hersir Cloud can't be reached; Share shows what goes up and
  what stays here side by side.
- **app.hersir.dev, writable for members** (`src/web/teams/cloud.ts`, `SharedBoard.tsx`): cards drag between columns, Add a
  card makes one at the bottom of a column (Hersir Cloud numbers it), and the card page edits the title, description,
  acceptance criteria, priority and assignee (with Assign to me) and takes comments. Each is a change of `POST
  /workspaces/{ws}/changes` with the web app's device id; a long text's `base_version` is the card's version the tab has, so
  a text someone changed meanwhile is refused rather than lost. After it the feed is read, and the computers hear
  `ws.changed`. Labels, Builds on, runs, files and archiving stay on the computers. A viewer's board keeps "You can only
  view Yotech's projects." under it.

## Teams in the UI test (HT-160)

`scripts/teams-cage.sh`, sourced by `scripts/ui-test.sh`, runs the Teams steps: a fake Hersir Cloud, and Hersirs that each
run in a headless cage of their own against it, each signed in as its own member without a browser. Every Teams card that
changes the screens adds its steps on this setup.

- **The build**: a release build never reads `HERSIR_CLOUD_URL`, `HERSIR_FAKE_KEYCHAIN` or `HERSIR_CLOUD_SIGN_IN_AS`, and
  always opens the browser to sign in, so the Teams steps run a debug build: `teams_app` makes it (`npm run tauri build --
  --debug --no-bundle` with `VITE_HERSIR_TEAMS=1`) when a source is newer, and copies it to `target/debug/hersir-teams`,
  where `cargo test` doesn't put its own build of the app. The other steps keep the release build. A debug build was
  picked over a Cargo feature because the guards are there already (`cfg(debug_assertions)` in `cloud.rs` and
  `secrets.rs`), and a feature would mean a second release build of the whole app that could slip into a release.
- **Signing in without a browser** (`cloud::sign_in_as`, debug builds only): with `HERSIR_CLOUD_URL` and
  `HERSIR_CLOUD_SIGN_IN_AS=<email>` set, the window's Sign in goes through `sign_in` as always, but fetches the sign-in
  address itself with `login_hint=<email>`, and the fake signs that account in at once (made when there is none).
- **The fake** (`fake-cloud`): `--control 0` starts its control endpoint (`gizai_cloud_client::fake::control`, its calls
  listed at the top of `fake_control.rs`), `--workspace <name> --member <email>[:<role>[:<name>]]…` sets up a workspace
  (the first member owns it), and `--ready-file <path>` writes `HERSIR_CLOUD_URL`, `HERSIR_CLOUD_ENTITLEMENT_KEY`,
  `HERSIR_FAKE_CLOUD_REVERB`, `HERSIR_FAKE_CLOUD_CONTROL` and `HERSIR_FAKE_CLOUD_WORKSPACE` once it is up.
- **A Hersir** (`teams_hersir <name> <email> [<data folder>]`): `.devdata/teams/<name>/` with a copy of the data folder (or
  a new one), a keychain file, and a home that `HOME`, `CLAUDE_CONFIG_DIR` and `CODEX_HOME` point into. `prep_teams`
  gives its database a device id of its own and the computer's name `<name>`, so two copies of the demo data are two
  computers ("Taken by Ben on Laptop"). `teams_start` puts the fake Claude Code and Codex first on its `PATH` as `claude`
  and `codex`, so an agent it starts (a column that starts cards by itself) never runs the real CLI.
- **Ending**: `teams_cloud` sets the EXIT, INT and TERM traps; `teams_end` ends only the PIDs the helper started (each
  Hersir's and the fake's `timeout`, which takes its own program with it), also after a failing step.

A step, in `scripts/ui-test.sh` after `gz_demo` (the steps run only on Linux, as the cage does):

```sh
source scripts/teams-cage.sh
teams_app || { echo "could not build the Teams app"; exit 1; }
teams_cloud --workspace Yotech --member ana@example.com:owner:Ana --member ben@example.com:member:Ben \
  --member vera@example.com:viewer:Vera || exit 1
teams_hersir PC ana@example.com .devdata/demo && teams_hersir Laptop ben@example.com || exit 1
teams_start PC board "teams-share" 90          # a mode the step adds to src/selftest.ts; each Hersir in its own cage
teams_start Laptop board "teams-open" 90
teams_wait PC || fail=1
teams_wait Laptop || fail=1
teams_ctl POST /teams/role ws="$TEAMS_WS" email=ben@example.com role=viewer   # the fake refuses Ben's changes now
teams_until 20 teams_claimed ben@example.com   # waits for what the other Hersir did
teams_end
```

- **Driving a window**: `teams_start <name> <route> <mode> [<seconds>]` starts that Hersir with `HERSIR_ROUTE` and
  `HERSIR_SELFTEST_MODE`, as `scripts/smoke-cage.sh` starts the release build; the self-test (`src/selftest.ts`) clicks
  and reads in it and writes its report, which `teams_wait` checks ("TEAMS OK PC" or "TEAMS FAIL PC") and `teams_report`
  prints. A self-test mode signs in with the real button: Settings → Hersir Cloud's Sign in (`steps:signin=button:text(Sign
  in)` does it in the steps mode). A Hersir's next start goes on from its last: its data and keychain stay.
- **The steps mode for Teams** (`runSteps` in `src/selftest.ts`): beside its clicks, `see:<selector>` (or
  `see@<ms>:<selector>`) checks that something shows, and `type:<selector>|<text>` types in a field, where
  `{last:<selector>}` types the last group of what another element shows. An account's first computer saves its recovery
  code before Settings → Hersir Cloud shows Workspaces: `type:#cloud-last-group|{last:.cloud-code-text}`, then Turn on Cloud
  Backup. With `TEAMS_SHOTS` set, a step that finds nothing fails `teams_wait` (`steps.json`). The four steps of
  `scripts/ui-test.sh` (34) show it all.
- **Two at once**: two starts run side by side; one Hersir's step waits for what the other did through Hersir itself (a
  shared project shows, a card's claim changes), and the script waits with `teams_until` and the control endpoint
  (`/teams/claims`, `/teams/feed`, `/teams/received`, `/accounts`).
- **The fake's side**: `teams_ctl` changes a role (`/teams/role`), a member's name (`/teams/name`), refuses one account's
  next call (`/fail?method=POST&path=/workspaces/<ws>/changes&status=403&code=role&email=ben@example.com`), or plays
  another computer (`/teams/take`, `/teams/touch`).
- **Stills**: `TEAMS_SHOTS=<folder>` gives each Hersir `HERSIR_TOUR_DIR=<folder>/<name>`, so its self-test can take
  stills there (`tour_still`).

## What HT-142 left of the design (HT-171)

HT-134's design notes are in `design/teams/` (its `README.md` names every frame and its words). Only with `TEAMS_ON`.

- **Starts cards by itself** (TD15): Open on this computer has a box on each of the project's columns here, a column's Auto,
  this computer's own (a column's `auto` isn't shared). It can be ticked only on a column that takes agents, with one of
  your agents picked and a next column; it starts as your own same-named column has it. `openSharedProject` takes `auto`:
  the column ids that start cards by themselves (none when left out); Hersir refuses a column that takes no agents, has no
  agent picked or has no next column.
- **A teammate's run** (TD22): a shared card another member holds says, while their run goes, "Frontend Agent for Ben Smit
  is working · 12 min" with the teal dot and "Taken by Ben Smit on MacBook · Claude Code, Opus 5.5", from the card's run
  summaries (`cardRunSummaries`, `ALLOWED`: the `run_summaries` rows Hersir Cloud's feed brings). Without a run: "Taken by
  Ben Smit on MacBook".
- **Assigned to you by** (TD21): a card that waits for your Take says who assigned it ("Assigned to you by Ana Ruiz"), from
  the card's activity; "Assigned to you" when that isn't known or you did it yourself.
- **The notices** (TC02, TC05, TC06, TC07): the outbox sends each item's refusal code, workspace, card, table, row and your
  text (`OutboxEntry`; HT-136's `OutboxItem` stays as it was). A card deleted on Hersir Cloud while you wrote
  (`deleted`) says so on its page with your text and Copy my text (Hersir Cloud has no call yet to restore a card, so
  there's no Restore). A comment the secret check held back says so under the comment, with Keep it here (its change is
  dropped; the comment stays here). Above the page, once: "You were removed from Yotech" (the `workspace-removed` event,
  with the workspace's name) and "You can only view Yotech's projects now" (your role went to Viewer), with Waiting to be
  sent when changes wait.
- **Taken by on app.hersir.dev** (TW42, TW44): the web board reads `GET /workspaces/{ws}/claims` with the rows, again on
  Reverb's `claim.changed`, every 30 seconds while Reverb is down and at each reconnect. A held card no agent works on says
  "Taken by Ana on PC" on the board; the card has Taken by in Properties and the holder's run in its Agent run, as on the
  desktop.
- **The phone's board** stays read-only: HT-134 draws it so (TP04).
