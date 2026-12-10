//! GA-404: the terminal key, which a terminal client (the terminal app, `hersir-tui`) sends in its hello to use Hersir's
//! client API on its socket (contract C1, `client`). It carries your full rights over this Hersir: a secret, like a
//! GitHub token.
//!
//! - Hersir makes it the first time it starts (`ensure`, from `run`'s setup; there is no switch), and again at a start
//!   that finds none that works: none in the keychain, or one the database doesn't know (a restore brought another
//!   computer's data).
//! - It is in the keychain only: service `Hersir`, account `terminal:<data dir key>` (`gizai_mcp::paths`),
//!   where `hersir-tui` reads it with the keyring crate. Never in a file, an environment variable or a log. A debug
//!   build with HERSIR_FAKE_KEYCHAIN keeps it in that file instead, under the same account, as every secret there.
//! - The database keeps only its fingerprint (its sha256, as a lasting token in `api_tokens` with the scope
//!   `{"client": "terminal"}`), when it was made, and when it was last used (`USED_KEY`, this computer's setting: at a
//!   hello, then at most once a minute while it is used).
//! - `terminal_client_status` answers that fingerprint (the first 16 hex characters of the sha256) and those two times;
//!   `terminal_client_new_key` replaces the key: the old one is refused at once, and the connections that used it end
//!   (`client::Clients::end_all`). Neither ever answers the key itself.
//! - Both commands are this computer's own: on `dispatch::LOCAL` (a terminal client may call them) and on `HOST_ONLY` (a
//!   Remote device may not).
use std::sync::{Mutex, PoisonError};

use gizai_core::{settings, tokens};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::State;

use crate::AppState;

type R<T> = Result<T, String>;

/// The terminal key's scope, exactly: `{"client": "terminal"}`. Only a key with it may speak the client API.
pub fn scope() -> Value {
    json!({"client": "terminal"})
}

/// This computer's setting with when the key was last used, and which key that was (its fingerprint).
pub const USED_KEY: &str = "terminal_key_used";

/// The use of a key is kept at most this often (ms).
const USED_EVERY_MS: i64 = 60_000;

/// How many hex characters of the key's sha256 its fingerprint shows.
pub const FINGERPRINT_LEN: usize = 16;

/// What `terminal_client_status` and `terminal_client_new_key` answer: never the key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalClientStatus {
    /// The key's fingerprint: the first 16 hex characters of its sha256. None while there is no key.
    pub fingerprint: Option<String>,
    /// When it was made (ms).
    pub made_at: Option<i64>,
    /// When a terminal client last used it (ms): its hello, and at most once a minute after that. None: never.
    pub last_used_at: Option<i64>,
}

/// `USED_KEY`'s value.
#[derive(Debug, Serialize, Deserialize)]
struct Used {
    fingerprint: String,
    at: i64,
}

/// One making of the key at a time (`ensure` at start, `new_key`).
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// The key's keychain account for this data folder: `terminal:<data dir key>`.
pub fn account(st: &AppState) -> String {
    gizai_mcp::paths::terminal_key_account(&st.data_dir)
}

/// A key's fingerprint, from its sha256 (as `api_tokens` keeps it).
fn fingerprint_of(sha256: &str) -> String {
    sha256.chars().take(FINGERPRINT_LEN).collect()
}

/// A key's fingerprint: the first 16 hex characters of its sha256.
pub fn fingerprint(key: &str) -> String {
    fingerprint_of(&tokens::sha256_hex(key))
}

/// Whether `token` is this Hersir's terminal key now: valid (not replaced), with exactly the terminal's scope.
pub fn is_key(st: &AppState, token: &str) -> bool {
    matches!(tokens::verify(&st.db, token), Ok(Some(g)) if g.scope == scope())
}

/// At start (`run`'s setup): the key is made when there is none that works, none in the keychain or one the database
/// doesn't know as the terminal key. Ok(true) when it made one. Never in a headless test run without the file that
/// stands in for the keychain: the caller says so.
pub fn ensure(st: &AppState) -> R<bool> {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(key) = st.terminal_keychain.get(&account(st))?
        && is_key(st, &key)
    {
        return Ok(false);
    }
    make(st)?;
    Ok(true)
}

/// A new key: in the keychain first, then its fingerprint in the database, which revokes the one before in the same
/// write. When the keychain refuses, nothing changes.
fn make(st: &AppState) -> R<()> {
    let key = tokens::new_token().map_err(|e| e.to_string())?;
    st.terminal_keychain.set(&account(st), &key)?;
    tokens::keep_lasting(&st.db, &st.you_id, scope(), &key).map_err(|e| e.to_string())
}

/// `terminal_client_new_key`: a new key in place of the old one, which is refused from now on; the connections that
/// used it end at once. Answers the new key's status, never the key.
pub fn new_key(st: &AppState) -> R<TerminalClientStatus> {
    {
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
        make(st)?;
    }
    st.clients.end_all();
    status(st)
}

/// `terminal_client_status`: the key's fingerprint, when it was made and when it was last used.
pub fn status(st: &AppState) -> R<TerminalClientStatus> {
    let Some(kept) = tokens::lasting(&st.db, &scope()).map_err(|e| e.to_string())? else {
        return Ok(TerminalClientStatus { fingerprint: None, made_at: None, last_used_at: None });
    };
    let fingerprint = fingerprint_of(&kept.sha256);
    let last_used_at = settings::get::<Used>(&st.db, USED_KEY).ok().flatten().filter(|u| u.fingerprint == fingerprint).map(|u| u.at);
    Ok(TerminalClientStatus { fingerprint: Some(fingerprint), made_at: Some(kept.created_at), last_used_at })
}

/// A terminal client used `key` now (its hello, a call): kept, at most once a minute.
pub fn used(st: &AppState, key: &str) {
    let fingerprint = fingerprint(key);
    let now = gizai_core::ids::now_ms();
    let last = settings::get::<Used>(&st.db, USED_KEY).ok().flatten();
    if last.is_some_and(|u| u.fingerprint == fingerprint && (0..USED_EVERY_MS).contains(&(now - u.at))) {
        return;
    }
    if let Err(e) = settings::set(&st.db, USED_KEY, &Used { fingerprint, at: now }) {
        eprintln!("hersir: keeping when the terminal key was last used failed: {e}");
    }
}

async fn off<T: Send + 'static>(st: &AppState, f: impl FnOnce(&AppState) -> R<T> + Send + 'static) -> R<T> {
    let st = st.clone();
    tauri::async_runtime::spawn_blocking(move || f(&st)).await.map_err(|e| e.to_string())?
}

// ---- the commands (on `dispatch::LOCAL` and `HOST_ONLY`) ----

/// The terminal key's fingerprint, when it was made and when it was last used; never the key.
#[tauri::command]
pub async fn terminal_client_status(st: State<'_, AppState>) -> R<TerminalClientStatus> {
    off(&st, status).await
}

/// A new terminal key in place of the old one, which stops working at once; answers its status, never the key.
#[tauri::command]
pub async fn terminal_client_new_key(st: State<'_, AppState>) -> R<TerminalClientStatus> {
    off(&st, new_key).await
}
