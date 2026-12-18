-- Hersir Cloud Teams, phase 2 (HT-136; research 3.1, 3.2 and 5.2): sharing a project from the computer it lives on.
-- * cloud_workspaces: the account's workspaces open on this computer, with your role and member id in each, the last
--   change of its feed this computer has seen, and the sharing schema's version it opened with.
-- * cloud_projects: the projects shared with a workspace: 'host' on the computer that shared it (only it writes in phase
--   2), 'copy' on a member's computer (phase 3).
-- * cloud_members: a workspace's members as actors (phase 3), `is_you` for your own.
-- * cloud_outbox: the changes to shared rows waiting to go to Hersir Cloud, in order (`seq`), filled by the triggers
--   `gizai_core::cloud_share` makes from sharing-schema.json at start. `project_id` is the shared project the row is in,
--   so stopping a share drops what still waits for it. A change Hersir Cloud or the secret check refused keeps its
--   reason in `refused_json` until it is tried again or dropped.
-- * cloud_audit_heads: the audit log's signed daily heads this computer was given (phase 1's log, kept to check it).
-- * run_summaries: what a run of a shared card shows the team (research 3.2): the agent, the member, the computer, the
--   CLI and model, when it started and ended, its status and outcome, its summary, branch, pull request and last commit.
--   Never its log, tool calls, diff or session.
-- These are this computer's own tables, but for run_summaries (sharing-schema.json's `shared`): a restore keeps them as
-- they are today (`scope::THIS_COMPUTER_TABLES`), and no column is ever dropped (A8).
CREATE TABLE cloud_workspaces (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    role TEXT NOT NULL,
    member_id TEXT NOT NULL,
    opened_at INTEGER NOT NULL,
    last_seq INTEGER NOT NULL DEFAULT 0,
    sharing_version INTEGER NOT NULL
) STRICT;
CREATE TABLE cloud_projects (
    project_id TEXT PRIMARY KEY REFERENCES projects(id),
    workspace_id TEXT NOT NULL,
    mode TEXT NOT NULL CHECK (mode IN ('host', 'copy')),
    opened_at INTEGER NOT NULL
) STRICT;
CREATE INDEX cloud_projects_workspace ON cloud_projects(workspace_id);
CREATE TABLE cloud_members (
    member_id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL,
    actor_id TEXT NOT NULL REFERENCES actors(id),
    role TEXT NOT NULL,
    is_you INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE TABLE cloud_outbox (
    seq INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    workspace_id TEXT NOT NULL,
    tbl TEXT NOT NULL,
    row_id TEXT NOT NULL,
    op TEXT NOT NULL,
    cols_json TEXT,
    base_version INTEGER,
    created_at INTEGER NOT NULL,
    sent_at INTEGER,
    refused_json TEXT,
    project_id TEXT
) STRICT;
CREATE INDEX cloud_outbox_waiting ON cloud_outbox(workspace_id, seq) WHERE sent_at IS NULL;
CREATE TABLE cloud_audit_heads (
    workspace_id TEXT NOT NULL,
    day TEXT NOT NULL,
    seq INTEGER NOT NULL,
    hash TEXT NOT NULL,
    sig TEXT NOT NULL,
    PRIMARY KEY (workspace_id, day)
) STRICT;
CREATE TABLE run_summaries (
    run_id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL,
    agent_name TEXT NOT NULL,
    agent_role TEXT,
    member_id TEXT,
    computer_name TEXT NOT NULL,
    cli TEXT,
    model TEXT,
    started_at INTEGER,
    ended_at INTEGER,
    status TEXT NOT NULL,
    outcome TEXT,
    summary TEXT,
    branch TEXT,
    pr_url TEXT,
    last_commit TEXT
) STRICT;
CREATE INDEX run_summaries_task ON run_summaries(task_id);
