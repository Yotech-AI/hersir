//! HT-127: Hersir's secrets live in one keychain item (`gizai_agents::secrets::OneItem`: the service `hersir`, the
//! account `secrets`), read once per start and kept in memory. Here, the app's side of it:
//! - `Left`: which old items, one per key, are still to move into the one item, kept in the setting `LEFT_KEY` so the
//!   move runs once; a secret that couldn't be read stays in it and is tried again at the next start;
//! - `status` and `try_again`: after the keychain said no (Deny, Cancel), Hersir Cloud, Bitbucket and the MCP sign-ins
//!   show one plain line (`secrets::SAID_NO`) with Try again, which asks the keychain once more.
use std::sync::Arc;

use gizai_agents::secrets::{MoveIn, SAID_NO};
use gizai_core::db::Db;
use gizai_core::settings;
use serde::{Deserialize, Serialize};

use crate::AppState;

/// The setting with the keys of the old items still to move into the one item: not there until the first read after
/// the update (then every key `known_keys` names is still to move), an empty list once the move is done. This
/// computer's own (`gizai_core::scope::THIS_COMPUTER`): a restore never brings another computer's.
pub const LEFT_KEY: &str = "keychain_left_to_move";

/// The old items Hersir knows of, by their keys: Hersir Cloud's token, key and device for the account this computer is
/// signed in to (`cloud::keychain_key`), and Bitbucket's login. Not the MCP servers' secrets: Hersir hasn't used them
/// since HT-20, and `servers_gone` takes them out at the same start, so moving them in would only ask for each.
pub fn known_keys(db: &Db) -> Vec<String> {
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct Account {
        id: String,
    }
    let mut keys = vec![];
    match settings::get::<Option<Account>>(db, crate::cloud::ACCOUNT_KEY) {
        Ok(account) => {
            if let Some(a) = account.flatten().filter(|a| !a.id.trim().is_empty()) {
                keys.extend(["token", "key", "device"].map(|what| crate::cloud::keychain_key(&a.id, what)));
            }
        }
        Err(e) => eprintln!("hersir: reading the Hersir Cloud account failed, so its secrets aren't moved into the one keychain item: {e}"),
    }
    keys.push(gizai_agents::bitbucket::KEY.to_string());
    keys
}

/// Which old items are still to move into the one item (`MoveIn`), kept in the setting `LEFT_KEY`.
pub struct Left {
    db: Arc<Db>,
}

impl Left {
    pub fn new(db: Arc<Db>) -> Self {
        Left { db }
    }
}

impl MoveIn for Left {
    fn left(&self) -> Result<Vec<String>, String> {
        match settings::get::<Vec<String>>(&self.db, LEFT_KEY).map_err(|e| e.to_string())? {
            Some(keys) => Ok(keys),
            None => Ok(known_keys(&self.db)),
        }
    }

    fn keep_left(&self, keys: &[String]) -> Result<(), String> {
        settings::set(&self.db, LEFT_KEY, &keys).map_err(|e| e.to_string())
    }
}

/// Whether Hersir can read its secrets now (`keychain_status`, `keychain_try_again`). `said_no`: the keychain said no in
/// this process, and nothing asks it again until Try again; `message` is the line to show then (`SAID_NO`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeychainStatus {
    pub said_no: bool,
    pub message: Option<String>,
}

impl KeychainStatus {
    fn of(said_no: bool) -> Self {
        KeychainStatus { said_no, message: said_no.then(|| SAID_NO.to_string()) }
    }
}

/// Whether the keychain said no in this process. Never asks the keychain, and never waits for it.
pub fn status(st: &AppState) -> KeychainStatus {
    KeychainStatus::of(st.keychain.said_no())
}

/// Try again: asks the keychain once more (one prompt at most), then tells Hersir Cloud's tab what it can read now.
/// Blocking: it waits for the keychain's prompt.
pub fn try_again(st: &AppState) -> KeychainStatus {
    if let Err(e) = st.keychain.try_again() {
        if e != SAID_NO {
            eprintln!("hersir: reading the keychain again failed: {e}");
        }
    }
    crate::cloud::changed(st);
    status(st)
}

/// Whether the keychain said no (`keychain_status`): Settings → Hersir Cloud and Bitbucket show the line and Try again.
#[tauri::command]
pub async fn keychain_status(st: tauri::State<'_, AppState>) -> Result<KeychainStatus, String> {
    Ok(status(&st))
}

/// Try again, after the keychain said no (`keychain_try_again`): asks it once more.
#[tauri::command]
pub async fn keychain_try_again(st: tauri::State<'_, AppState>) -> Result<KeychainStatus, String> {
    let st = st.inner().clone();
    tauri::async_runtime::spawn_blocking(move || try_again(&st)).await.map_err(|e| e.to_string())
}
