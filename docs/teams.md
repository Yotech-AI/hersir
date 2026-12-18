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
