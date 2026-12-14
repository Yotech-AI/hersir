//! HT-20: Hersir keeps no list of MCP servers: the Chief and the agents use your coding CLI's own. What Hersir kept for its
//! list goes once, at the first start after the update: the servers' secrets in the keychain (the app deletes those, by
//! the keys `Had::secrets` gives), the settings `KEYS`, and then, when there were servers, one note in the chat names them
//! and says how to add the ones you still want to your CLI (`note`).
//!
//! The setting `mcp_servers` being there is what makes the note happen: `finish` deletes it with the others in the same
//! write as the note, so the note comes once. Without that setting (you never added a server) the other `KEYS` can still
//! be there, as every run and chat turn kept `cli_tools_seen` and `mcp_last_run`: `left` says so, and `finish` without
//! names deletes them, with no note. `mcp_browser` stays: the browser is Hersir's own (`cli_tools::BROWSER`).
use rusqlite::OptionalExtension;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::Result;
use crate::chat::NewMessage;
use crate::db::Db;

/// The settings of Hersir's list of MCP servers: the list itself (`mcp_servers`, which `had` reads), what List tools found
/// (`mcp_tools`), the servers' states in each agent's last run (`mcp_last_run`), and the tools the agent form showed per
/// agent and per CLI (`cli_tools_seen`, `cli_tools_asked`).
pub const KEYS: [&str; 5] = ["mcp_servers", "mcp_tools", "mcp_last_run", "cli_tools_seen", "cli_tools_asked"];

/// The note's `meta.kind` in the chat.
pub const NOTE_KIND: &str = "servers_gone";

/// One server in Hersir's list as it was saved: what its secrets in the keychain are found by, and its name for the note.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Had {
    pub id: String,
    pub name: String,
    /// Its environment lines' names (a command server): their values are in the keychain.
    pub env_names: Vec<String>,
    /// Its header lines' names (an address server): their values are in the keychain.
    pub header_names: Vec<String>,
}

impl Had {
    /// The keychain keys of its secrets, as Hersir saved them: `mcp/<id>/env/<name>` and `mcp/<id>/header/<name>` per
    /// line, and `mcp/<id>/oauth` for a sign-in. None for a server without an id (nothing was saved under it).
    pub fn secrets(&self) -> Vec<String> {
        let id = self.id.trim();
        if id.is_empty() {
            return vec![];
        }
        let lines = self.env_names.iter().map(|n| format!("mcp/{id}/env/{n}"))
            .chain(self.header_names.iter().map(|n| format!("mcp/{id}/header/{n}")));
        lines.chain(std::iter::once(format!("mcp/{id}/oauth"))).collect()
    }
}

/// The servers Hersir had (the setting `mcp_servers`), in their order; an entry that can't be read is left out. None when
/// that setting is gone (since `finish`): then there is nothing left to do.
pub fn had(db: &Db) -> Result<Option<Vec<Had>>> {
    let raw: Option<String> = db.read(|c| {
        Ok(c.query_row("SELECT value_json FROM settings WHERE key=?1 AND org_id=''", [KEYS[0]], |r| r.get(0)).optional()?)
    })?;
    let Some(raw) = raw else { return Ok(None) };
    let list = serde_json::from_str::<Value>(&raw).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default();
    Ok(Some(list.into_iter().filter_map(|v| serde_json::from_value::<Had>(v).ok()).collect()))
}

/// Whether any of the settings `KEYS` is still there (app-wide, not an org's own). Before HT-20 every run and chat turn
/// kept `cli_tools_seen` and `mcp_last_run`, also when you never added a server, so `had` alone doesn't say whether there
/// is something to delete.
pub fn left(db: &Db) -> Result<bool> {
    db.read(|c| {
        let n: i64 = c.query_row(
            "SELECT COUNT(*) FROM settings WHERE org_id='' AND key IN (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![KEYS[0], KEYS[1], KEYS[2], KEYS[3], KEYS[4]],
            |r| r.get(0),
        )?;
        Ok(n > 0)
    })
}

/// The servers' names for the note: each once, in the list's order, without empty ones.
pub fn names(had: &[Had]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for n in had.iter().map(|h| h.name.trim()).filter(|n| !n.is_empty()) {
        if !out.iter().any(|o| o == n) {
            out.push(n.to_string());
        }
    }
    out
}

/// The note in the chat: the servers Hersir had (`names`), and what to do about them. Plain text, as the chat shows a note:
/// no backticks around the command.
pub fn note(names: &[String]) -> String {
    format!("Hersir no longer keeps a list of MCP servers. It had: {}. Add the ones you still want to your CLI, for example with \
             claude mcp add.", names.join(", "))
}

/// In one write: the note (`note`, `NOTE_KIND`) in the chat `thread_id` when `names` has a server and there is a chat, and
/// the settings `KEYS` gone, so this happens once. Returns the note's message id when it was saved.
pub fn finish(db: &Db, thread_id: Option<&str>, names: &[String]) -> Result<Option<String>> {
    db.write(None, |w| {
        let note_id = match thread_id.filter(|_| !names.is_empty()) {
            Some(thread) => Some(crate::chat::insert_message(w, &NewMessage {
                thread_id: thread.to_string(), role: "system".into(), body_md: Some(note(names)),
                meta: Some(json!({"kind": NOTE_KIND, "servers": names})), ..Default::default()
            })?),
            None => None,
        };
        for key in KEYS {
            w.conn().execute("DELETE FROM settings WHERE key=?1 AND org_id=''", [key])?;
        }
        Ok(note_id)
    })
}
