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
  **Drop**. `member.removed` takes the workspace off this computer; its projects stay here, no longer shared.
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
