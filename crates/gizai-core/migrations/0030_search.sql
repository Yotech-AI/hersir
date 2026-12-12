-- HT-27: search over every message, and over cards and their pull requests (at the end). Your messages and the Chief's
-- (roles 'user' and 'agent'), in the main chat and in earlier chats, go in a full-text index, so a word from a message
-- months back is found without reading the chat (gizai_core::search). Tool calls and Hersir's notes stay out, as in the
-- search of Earlier chats. No column goes (A8).
--
-- The index holds no copy of the text (content=''): a hit is read from chat_messages by its rowid, which is the message's
-- rowid. contentless_delete=1 lets the triggers below take a message out by its rowid. Words are split and folded as in the
-- table `search` (0001): case and accents don't count, so "cafe" finds "Café".
CREATE VIRTUAL TABLE IF NOT EXISTS chat_search USING fts5(
  body,
  content = '', contentless_delete = 1,
  tokenize = 'unicode61 remove_diacritics 2'
);

-- What is indexed of a message: its text with the scheme and kind of its links to Hersir's items taken out
-- (`[GA-12 - Fix the login](hersir:task/GA-12)` is indexed as `[GA-12 - Fix the login](GA-12)`), so "hersir" or "task" doesn't
-- find every message that links a card. The same expression three times: when a message is written, when it changes, and
-- below for the messages there are.

-- A message written: in the index when it is yours or the Chief's and has text.
CREATE TRIGGER IF NOT EXISTS chat_search_added AFTER INSERT ON chat_messages
  WHEN NEW.role IN ('user', 'agent') AND NEW.deleted_at IS NULL AND NEW.body_md IS NOT NULL
BEGIN
  INSERT INTO chat_search(rowid, body) VALUES (NEW.rowid,
    replace(replace(replace(replace(replace(replace(replace(replace(NEW.body_md,
      '](gizai:', '](hersir:'), '](hersir:task/', ']('), '](hersir:project/', ']('), '](hersir:client/', ']('),
      '](hersir:agent/', ']('), '](hersir:person/', ']('), '](hersir:doc/', ']('), '](hersir:', ']('));
END;

-- A message edited or deleted (deleted_at): out of the index as it was, and in again as it is now when it still counts.
CREATE TRIGGER IF NOT EXISTS chat_search_changed AFTER UPDATE OF body_md, role, deleted_at ON chat_messages
BEGIN
  DELETE FROM chat_search WHERE rowid = OLD.rowid;
  INSERT INTO chat_search(rowid, body)
    SELECT NEW.rowid,
      replace(replace(replace(replace(replace(replace(replace(replace(NEW.body_md,
        '](gizai:', '](hersir:'), '](hersir:task/', ']('), '](hersir:project/', ']('), '](hersir:client/', ']('),
        '](hersir:agent/', ']('), '](hersir:person/', ']('), '](hersir:doc/', ']('), '](hersir:', '](')
    WHERE NEW.role IN ('user', 'agent') AND NEW.deleted_at IS NULL AND NEW.body_md IS NOT NULL;
END;

-- A message removed from the table: out of the index.
CREATE TRIGGER IF NOT EXISTS chat_search_gone AFTER DELETE ON chat_messages
BEGIN
  DELETE FROM chat_search WHERE rowid = OLD.rowid;
END;

-- Once: the messages there are.
INSERT INTO chat_search(rowid, body)
  SELECT rowid,
    replace(replace(replace(replace(replace(replace(replace(replace(body_md,
      '](gizai:', '](hersir:'), '](hersir:task/', ']('), '](hersir:project/', ']('), '](hersir:client/', ']('),
      '](hersir:agent/', ']('), '](hersir:person/', ']('), '](hersir:doc/', ']('), '](hersir:', '](')
  FROM chat_messages
  WHERE role IN ('user', 'agent') AND deleted_at IS NULL AND body_md IS NOT NULL
  ORDER BY rowid;

-- Cards and their pull requests, for the same search: a card's identifier, title and description, and its pull request's
-- number (the digits at the end of its link: …/pull/212, …/pull-requests/7). Archived cards (deleted_at) stay out. Kept the
-- same way, by the triggers below, and filled once. The cards' group looks in the first three columns, the pull requests'
-- group in the identifier, the title and the number.
CREATE VIRTUAL TABLE IF NOT EXISTS task_search USING fts5(
  identifier, title, body, pr,
  content = '', contentless_delete = 1,
  tokenize = 'unicode61 remove_diacritics 2'
);

CREATE TRIGGER IF NOT EXISTS task_search_added AFTER INSERT ON tasks
  WHEN NEW.deleted_at IS NULL
BEGIN
  INSERT INTO task_search(rowid, identifier, title, body, pr) VALUES (NEW.rowid, NEW.identifier, NEW.title, NEW.description_md,
    substr(rtrim(NEW.pr_url, '/'), length(rtrim(rtrim(NEW.pr_url, '/'), '0123456789')) + 1));
END;

CREATE TRIGGER IF NOT EXISTS task_search_changed AFTER UPDATE OF identifier, title, description_md, pr_url, deleted_at ON tasks
BEGIN
  DELETE FROM task_search WHERE rowid = OLD.rowid;
  INSERT INTO task_search(rowid, identifier, title, body, pr)
    SELECT NEW.rowid, NEW.identifier, NEW.title, NEW.description_md,
      substr(rtrim(NEW.pr_url, '/'), length(rtrim(rtrim(NEW.pr_url, '/'), '0123456789')) + 1)
    WHERE NEW.deleted_at IS NULL;
END;

CREATE TRIGGER IF NOT EXISTS task_search_gone AFTER DELETE ON tasks
BEGIN
  DELETE FROM task_search WHERE rowid = OLD.rowid;
END;

INSERT INTO task_search(rowid, identifier, title, body, pr)
  SELECT rowid, identifier, title, description_md, substr(rtrim(pr_url, '/'), length(rtrim(rtrim(pr_url, '/'), '0123456789')) + 1)
  FROM tasks
  WHERE deleted_at IS NULL
  ORDER BY rowid;
