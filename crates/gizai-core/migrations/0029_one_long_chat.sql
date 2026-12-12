-- HT-11: one chat lives for months, so nothing reads all of it, and its CLI session is renewed now and then (A11). No column
-- goes (A8).

-- The cards a chat names, kept as each message is written (gizai_core::chat): the cards the Chief's messages link
-- (kind 'link', task_id the card as linked, its identifier in upper case) and the tool calls whose result put a card on the
-- waiting-for-OK hold (kind 'hold', task_id the card's id). A chat's first page reads its linked and held cards here,
-- instead of every message. Filled once from the messages there are (`chat::fill_chat_cards`); a message that is deleted
-- takes its rows along (the triggers below).
CREATE TABLE IF NOT EXISTS chat_cards (
  thread_id  TEXT NOT NULL,
  task_id    TEXT NOT NULL,
  message_id TEXT NOT NULL,
  kind       TEXT NOT NULL DEFAULT 'link' CHECK (kind IN ('link','hold')),
  UNIQUE (message_id, kind, task_id)
);
CREATE INDEX IF NOT EXISTS chat_cards_thread ON chat_cards(thread_id, kind);

CREATE TRIGGER IF NOT EXISTS chat_cards_deleted AFTER UPDATE OF deleted_at ON chat_messages
  WHEN NEW.deleted_at IS NOT NULL
BEGIN
  DELETE FROM chat_cards WHERE message_id = NEW.id;
END;

CREATE TRIGGER IF NOT EXISTS chat_cards_gone AFTER DELETE ON chat_messages
BEGIN
  DELETE FROM chat_cards WHERE message_id = OLD.id;
END;

-- The chat's CLI session, after its last answer: when that answer ended, how many tokens the session's context held then and
-- how many the model has room for. A message 12 hours after it, or after an answer that filled more than 60% of the context,
-- starts a new session with a short hand-over. Sessions there are already get the end of their chat's last answer.
ALTER TABLE chat_threads ADD COLUMN session_at INTEGER;
ALTER TABLE chat_threads ADD COLUMN session_context INTEGER;
ALTER TABLE chat_threads ADD COLUMN session_window INTEGER;
UPDATE chat_threads SET session_at = (SELECT max(COALESCE(r.ended_at, r.created_at)) FROM runs r WHERE r.chat_thread_id = chat_threads.id)
  WHERE session_id IS NOT NULL;

-- What the session was last told in a message, now that the Chief's system prompt stays the same from turn to turn (so the
-- CLI's prompt cache holds): the date (YYYY-MM-DD, UTC) and a fingerprint of its Memory block. A turn tells them again only
-- when they changed, and a new session always.
ALTER TABLE chat_threads ADD COLUMN told_day TEXT;
ALTER TABLE chat_threads ADD COLUMN told_memory TEXT;

-- runs.cache_read_tokens (there since 0001, empty until now) gets what of a run's input tokens the CLI read from its prompt
-- cache (part of input_tokens): an answer's details say how much (runs::set_cache_reads).
