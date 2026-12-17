-- HT-7: what the Chief asks you lands in the main chat, as a message of its that waits for you (a waiting item), no longer
-- in a chat of its own: the message's kind, the cards it is about, whether you answered or dismissed it (the columns 0008
-- put on chat_threads) and up to three short ready answers. Its title is in meta_json ({"title": …}). Every message that is
-- there already is no item (kind NULL). The chats the Chief started that still wait for you become one item each when
-- Hersir starts (gizai_core::chat::lead_chats_to_items); no chat and no column goes.
ALTER TABLE chat_messages ADD COLUMN kind TEXT CHECK (kind IN ('question','approval'));  -- set: the Chief asks you something
ALTER TABLE chat_messages ADD COLUMN task_ids_json TEXT NOT NULL DEFAULT '[]';           -- the cards it is about
ALTER TABLE chat_messages ADD COLUMN answered_at INTEGER;   -- you sent a message that answers it
ALTER TABLE chat_messages ADD COLUMN dismissed_at INTEGER;  -- you dismissed it, or a newer item on its cards took its place
ALTER TABLE chat_messages ADD COLUMN answers_json TEXT NOT NULL DEFAULT '[]';            -- its ready answers, at most three

-- The items that wait for you: the Inbox, its count and the notifications read them at every change, and messages only
-- grow. Only those items are in it, so it stays small. See 0018.
CREATE INDEX IF NOT EXISTS chat_messages_waiting ON chat_messages(created_at)
  WHERE kind IS NOT NULL AND answered_at IS NULL AND dismissed_at IS NULL;
