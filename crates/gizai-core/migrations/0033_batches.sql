-- HT-111: feature batches. Related cards of one project merge into one feature branch (`hersir/batch-<slug>`, made from the
-- project's main branch) without a QA round each; once the last one is merged there, one QA card tests the whole batch and
-- opens one pull request from the feature branch into main (`gizai_core::batches`). No column goes (A8), and nothing is
-- added to an existing table: a card's batch is a row of `batch_cards`.

-- A batch: its name, its feature branch, the QA card Hersir made for it once every card was merged there, and when its pull
-- request into main was merged.
CREATE TABLE IF NOT EXISTS batches (
  id TEXT PRIMARY KEY,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  created_by TEXT,
  project_id TEXT NOT NULL REFERENCES projects(id),
  name TEXT NOT NULL,
  branch TEXT NOT NULL,
  qa_task_id TEXT REFERENCES tasks(id),
  merged_at INTEGER
) STRICT;
-- One batch per feature branch in a project.
CREATE UNIQUE INDEX IF NOT EXISTS batches_branch ON batches(project_id, branch);

-- A card in a batch: at most one batch per card, in the batch's order (`pos`). `merged_at`: when its pull request was merged
-- into the feature branch; cleared when the batch's QA sends it back to its builder.
CREATE TABLE IF NOT EXISTS batch_cards (
  task_id TEXT PRIMARY KEY REFERENCES tasks(id) ON DELETE CASCADE,
  batch_id TEXT NOT NULL REFERENCES batches(id) ON DELETE CASCADE,
  pos INTEGER NOT NULL,
  merged_at INTEGER,
  created_at INTEGER NOT NULL
) STRICT;
CREATE INDEX IF NOT EXISTS batch_cards_batch ON batch_cards(batch_id, pos);
