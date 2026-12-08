//! The terminal key, which hersir-tui sends in its hello (contract C1): Hersir makes it the first time it starts and keeps
//! it in the keychain, service `Hersir`, account `terminal:<data dir key>` (`gizai_mcp::paths`); hersir-tui only reads it,
//! with the keyring crate, as Hersir writes it. On macOS the keychain may ask once whether hersir-tui may read it.
//!
//! A debug build reads HERSIR_FAKE_KEYCHAIN (else GIZAI_FAKE_KEYCHAIN) instead when it is set, as a debug Hersir keeps
//! its secrets in that file in headless tests and QA runs (gizai-agents' `secrets::FileKeychain`): one JSON object,
//! account → key. A release build always reads the keychain.
use std::fmt;
use std::path::{Path, PathBuf};

/// Why there is no key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyError {
    /// None in the keychain for this data folder: Hersir makes it at its first start.
    Missing,
    /// No keychain runs (Linux: no Secret Service).
    NoKeychain,
    /// The keychain refused: why, in its words.
    Refused(String),
}

impl fmt::Display for KeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            KeyError::Missing => f.write_str("hersir-tui finds no terminal key. Start Hersir once: it makes the terminal key."),
            KeyError::NoKeychain if cfg!(target_os = "linux") => f.write_str(
                "hersir-tui reads the terminal key from the keychain, and no keychain is running: start a Secret Service, \
                 such as gnome-keyring or KeePassXC, then try again.",
            ),
            KeyError::NoKeychain => f.write_str("hersir-tui reads the terminal key from the keychain, and no keychain is running."),
            KeyError::Refused(why) => write!(f, "hersir-tui can't read the terminal key from the keychain: {why}"),
        }
    }
}

/// The terminal key for the data folder `data_dir`.
pub fn read(data_dir: &Path) -> Result<String, KeyError> {
    let account = gizai_mcp::paths::terminal_key_account(data_dir);
    if let Some(file) = fake_file() {
        return in_file(&file, &account);
    }
    let entry = keyring::Entry::new(gizai_mcp::paths::TERMINAL_KEY_SERVICE, &account).map_err(refused)?;
    match entry.get_password() {
        Ok(key) if !key.is_empty() => Ok(key),
        Ok(_) | Err(keyring::Error::NoEntry) => Err(KeyError::Missing),
        Err(e) => Err(refused(e)),
    }
}

/// What the keychain said, in plain words and never with a value (as gizai-agents' `secrets` says it).
fn refused(e: keyring::Error) -> KeyError {
    use keyring::Error as E;
    let why = match &e {
        E::PlatformFailure(inner) | E::NoStorageAccess(inner) => {
            let said = inner.to_string();
            if ["no secret service provider", "ServiceUnknown", "was not provided by any", "DBus.Error.Spawn"].iter().any(|s| said.contains(s)) {
                return KeyError::NoKeychain;
            }
            if said.contains("prompt dismissed") {
                "its prompt was dismissed: run hersir-tui again and allow it.".to_string()
            } else if said.contains("locked") {
                "it is locked: unlock it, then try again.".to_string()
            } else {
                said
            }
        }
        E::NoEntry => return KeyError::Missing,
        E::BadEncoding(_) => "what it holds for Hersir's terminal isn't text.".to_string(),
        E::Ambiguous(items) => format!("it holds {} entries for Hersir's terminal.", items.len()),
        other => other.to_string(),
    };
    KeyError::Refused(why)
}

/// The file that stands in for the keychain: HERSIR_FAKE_KEYCHAIN (else GIZAI_FAKE_KEYCHAIN), in a debug build only.
fn fake_file() -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    {
        let new = std::env::var_os("HERSIR_FAKE_KEYCHAIN").filter(|v| !v.is_empty());
        new.or_else(|| std::env::var_os("GIZAI_FAKE_KEYCHAIN")).filter(|v| !v.is_empty()).map(PathBuf::from)
    }
    #[cfg(not(debug_assertions))]
    {
        None
    }
}

/// The key under `account` in the file standing in for the keychain.
fn in_file(file: &Path, account: &str) -> Result<String, KeyError> {
    let text = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(KeyError::Missing),
        Err(e) => return Err(KeyError::Refused(format!("its test file {} can't be read ({e}).", file.display()))),
    };
    if text.trim().is_empty() {
        return Err(KeyError::Missing);
    }
    let values: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&text)
        .map_err(|_| KeyError::Refused(format!("its test file {} isn't a JSON object of texts.", file.display())))?;
    match values.get(account).and_then(|v| v.as_str()) {
        Some(key) if !key.is_empty() => Ok(key.to_string()),
        _ => Err(KeyError::Missing),
    }
}
