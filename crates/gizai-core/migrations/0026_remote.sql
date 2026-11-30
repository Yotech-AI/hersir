-- Hersir on your other computers (GA-325, research 5.8): this computer's own tables, never sent anywhere.
-- * remote_devices: on a host, the devices paired with it: their Hersir Cloud ids, names and kinds, the public keys
--   pinned at pairing, what each may do (scope: everything a remote device may, or the board and chat only), and when
--   it paired, was last connected and was removed.
-- * remote_log: on a host, the writes devices made here (GA-373 keeps them 30 days): the command and its card or chat.
-- * remote_hosts: on a desktop, the hosts it is paired with, their pinned keys, and each host's directory (its projects
--   only, no data: GA-374).
CREATE TABLE remote_devices (
    device_id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('desktop', 'web')),
    box_pub BLOB NOT NULL,
    sign_pub BLOB NOT NULL,
    scope TEXT NOT NULL CHECK (scope IN ('full', 'board')),
    push_on INTEGER NOT NULL DEFAULT 0,
    paired_at INTEGER NOT NULL,
    last_seen_at INTEGER,
    removed_at INTEGER
) STRICT;
CREATE TABLE remote_log (
    id INTEGER PRIMARY KEY,
    device_id TEXT NOT NULL,
    at INTEGER NOT NULL,
    cmd TEXT NOT NULL,
    target TEXT
) STRICT;
CREATE INDEX remote_log_device_at ON remote_log(device_id, at);
CREATE TABLE remote_hosts (
    host_id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    box_pub BLOB NOT NULL,
    sign_pub BLOB NOT NULL,
    paired_at INTEGER NOT NULL,
    directory_json TEXT,
    directory_at INTEGER
) STRICT;
