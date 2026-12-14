-- HT-44: each project has its own Coordinator, one fixed agent per project that Hersir makes (gizai_core::coordinator). No
-- column goes (A8).

-- The project a Coordinator coordinates; NULL for every other agent. One Coordinator per project.
ALTER TABLE agent_configs ADD COLUMN coordinator_of TEXT REFERENCES projects(id);
CREATE UNIQUE INDEX IF NOT EXISTS agent_configs_coordinator ON agent_configs(coordinator_of) WHERE coordinator_of IS NOT NULL;

-- A Coordinator's own chat thread names its project; NULL for the Chief's chats. Such a thread is never the main chat, and
-- doesn't show in Earlier chats or in the search. One per project.
ALTER TABLE chat_threads ADD COLUMN coordinator_of TEXT REFERENCES projects(id);
CREATE UNIQUE INDEX IF NOT EXISTS chat_threads_coordinator ON chat_threads(coordinator_of) WHERE coordinator_of IS NOT NULL AND deleted_at IS NULL;

-- A Coordinator is fixed: it isn't deleted, it leaves no team, it keeps its role and its project. Hersir's own code refuses
-- these with a sentence of its own first; these are the last word, whatever writes.
CREATE TRIGGER IF NOT EXISTS coordinator_not_deleted BEFORE UPDATE OF deleted_at ON actors
  WHEN NEW.deleted_at IS NOT NULL AND EXISTS (SELECT 1 FROM agent_configs g WHERE g.actor_id = NEW.id AND g.coordinator_of IS NOT NULL)
BEGIN
  SELECT RAISE(ABORT, 'a project''s Coordinator can''t be deleted');
END;

CREATE TRIGGER IF NOT EXISTS coordinator_not_removed BEFORE DELETE ON actors
  WHEN EXISTS (SELECT 1 FROM agent_configs g WHERE g.actor_id = OLD.id AND g.coordinator_of IS NOT NULL)
BEGIN
  SELECT RAISE(ABORT, 'a project''s Coordinator can''t be deleted');
END;

CREATE TRIGGER IF NOT EXISTS coordinator_member_stays BEFORE UPDATE OF deleted_at ON team_members
  WHEN NEW.deleted_at IS NOT NULL AND EXISTS (SELECT 1 FROM agent_configs g WHERE g.actor_id = NEW.actor_id AND g.coordinator_of IS NOT NULL)
BEGIN
  SELECT RAISE(ABORT, 'a project''s Coordinator can''t be deleted');
END;

CREATE TRIGGER IF NOT EXISTS coordinator_member_not_removed BEFORE DELETE ON team_members
  WHEN EXISTS (SELECT 1 FROM agent_configs g WHERE g.actor_id = OLD.actor_id AND g.coordinator_of IS NOT NULL)
BEGIN
  SELECT RAISE(ABORT, 'a project''s Coordinator can''t be deleted');
END;

CREATE TRIGGER IF NOT EXISTS coordinator_keeps_role BEFORE UPDATE OF role_key ON team_members
  WHEN NEW.role_key IS NOT 'coordinator' AND EXISTS (SELECT 1 FROM agent_configs g WHERE g.actor_id = NEW.actor_id AND g.coordinator_of IS NOT NULL)
BEGIN
  SELECT RAISE(ABORT, 'a project''s Coordinator keeps its role');
END;

CREATE TRIGGER IF NOT EXISTS coordinator_keeps_project BEFORE UPDATE OF coordinator_of ON agent_configs
  WHEN OLD.coordinator_of IS NOT NULL AND NEW.coordinator_of IS NOT OLD.coordinator_of
BEGIN
  SELECT RAISE(ABORT, 'a project''s Coordinator keeps its project');
END;

CREATE TRIGGER IF NOT EXISTS coordinator_on_no_column BEFORE INSERT ON column_agents
  WHEN EXISTS (SELECT 1 FROM agent_configs g WHERE g.actor_id = NEW.actor_id AND g.coordinator_of IS NOT NULL)
BEGIN
  SELECT RAISE(ABORT, 'a project''s Coordinator works on no column');
END;
