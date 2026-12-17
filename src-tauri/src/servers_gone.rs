//! HT-20: Hersir keeps no list of MCP servers any more: the Chief and the agents use your coding CLI's own. At the first
//! start after the update, once (`gizai_core::servers_gone`): the secrets Hersir kept for its servers leave the keychain,
//! the list's settings go, and when there were servers, the chat you write in gets one note that names them and says to
//! add the ones you still want to your CLI. Without a list (you never added a server) the settings every run and chat turn
//! kept before HT-20 go all the same, with no note.
use crate::AppState;
use crate::runs::Note;

/// What `at_start` did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Gone {
    /// The servers Hersir had, by name, as the note names them.
    pub servers: Vec<String>,
    /// The note's message id; None without servers, or without a chat to put it in (no Chief yet).
    pub note: Option<String>,
    /// The keychain keys that couldn't be deleted (never their values): they stay in the keychain, unused.
    pub secrets_left: Vec<String>,
}

/// Once, when Hersir starts (the app's setup, after `open_state`): deletes the secrets of the servers Hersir had from
/// `st.keychain` (their keys only: `Had::secrets`), then in one write puts the note in the main chat (`chat::main_chat`,
/// made for the Chief when you wrote in none yet) and deletes the list's settings. Without the list, the other settings it
/// names that are still there go too (`leftovers`). None when nothing was left, so nothing happened, or when it can't be
/// read (why goes to stderr, and the next start tries again).
///
/// HT-127: the system's keychain is one item now (`secrets::OneItem`), which never holds these keys (they aren't moved
/// into it), so deleting them changes nothing there: their old items stay in the keychain, unused, as deleting each would
/// make macOS ask for the keychain password again.
///
/// Tests give their state a keychain in memory (`test_state`) before they call this: never call it with the system's
/// keychain on a data folder that isn't the one Hersir runs on.
pub fn at_start(st: &AppState) -> Option<Gone> {
    let had = match gizai_core::servers_gone::had(&st.db) {
        Ok(Some(had)) => had,
        Ok(None) => return leftovers(st),
        Err(e) => {
            eprintln!("hersir: reading the MCP servers Hersir kept failed, so they stay until the next start: {e}");
            return None;
        }
    };
    let mut secrets_left = vec![];
    for key in had.iter().flat_map(|h| h.secrets()) {
        if let Err(e) = st.keychain.delete(&key) {
            eprintln!("hersir: deleting {key}, a secret of an MCP server Hersir kept, from the keychain failed: {e}");
            secrets_left.push(key);
        }
    }
    let servers = gizai_core::servers_gone::names(&had);
    let thread = if servers.is_empty() {
        None
    } else {
        match crate::chat::main_chat(st) {
            Ok(t) => Some(t.id),
            Err(e) => {
                eprintln!("hersir: no chat for the note on the MCP servers Hersir kept ({}): {e}", servers.join(", "));
                None
            }
        }
    };
    let note = match gizai_core::servers_gone::finish(&st.db, thread.as_deref(), &servers) {
        Ok(note) => note,
        Err(e) => {
            eprintln!("hersir: removing the MCP servers Hersir kept failed, so they stay until the next start: {e}");
            return None;
        }
    };
    (st.notify)(Note::RowsChanged("settings"));
    if let Some(id) = &note {
        crate::chat::show_again(st, id);
    }
    if !secrets_left.is_empty() {
        eprintln!("hersir: {} secrets of the MCP servers Hersir kept stay in the keychain, unused", secrets_left.len());
    }
    Some(Gone { servers, note, secrets_left })
}

/// No list of servers (you never added one, or it went at an earlier start): before HT-20 every run and chat turn still
/// kept `cli_tools_seen` and `mcp_last_run`, so those settings, and any other of `KEYS` left, go now, with no note and no
/// secret to delete. `Gone::default()` when some went; None when none was left, or when that can't be read or written
/// (why goes to stderr, and the next start tries again).
fn leftovers(st: &AppState) -> Option<Gone> {
    match gizai_core::servers_gone::left(&st.db) {
        Ok(true) => {}
        Ok(false) => return None,
        Err(e) => {
            eprintln!("hersir: reading the settings Hersir kept for MCP servers failed, so they stay until the next start: {e}");
            return None;
        }
    }
    if let Err(e) = gizai_core::servers_gone::finish(&st.db, None, &[]) {
        eprintln!("hersir: removing the settings Hersir kept for MCP servers failed, so they stay until the next start: {e}");
        return None;
    }
    (st.notify)(Note::RowsChanged("settings"));
    Some(Gone::default())
}
