//! Secrets Hersir keeps for you, like Hersir Cloud's: in your keychain (the Secret Service on Linux, like GNOME Keyring or
//! KeePassXC; the login keychain on macOS; the Credential Manager on Windows), never in Hersir's database.
//!
//! HT-127: all of them in one keychain item (`OneItem`): the service `hersir`, the account `secrets`, holding a JSON
//! object key → value. A start reads it once and keeps it in memory, so macOS asks for the keychain password once at
//! most, whatever the number of threads and uses. Before, each secret was an item of its own (since 0.17.0 under
//! `hersir`, with the ones saved under `gizai` before still found: `WithOld`, GA-249); those are moved into the one item
//! once (`MoveIn`) and stay where they are, for an older Hersir after a downgrade. When the keychain says no (Deny,
//! Cancel), Hersir asks no more in that process (`SAID_NO`) until you press Try again (`Keychain::try_again`).
//!
//! HT-20: the MCP servers' secrets Hersir kept until then (`mcp/<server id>/…`) are deleted once at the first start after
//! the update (`gizai_core::servers_gone`).
//! Headless UI tests and QA runs use a file in its place (HERSIR_FAKE_KEYCHAIN, a debug build only), unit tests memory.
//! Errors are plain sentences and never hold a value.
use std::collections::{BTreeMap, HashMap};
use std::io::{ErrorKind, Write};
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError, TryLockError};

/// The keychain service every Hersir secret is saved under: the one item (`ITEM`) since HT-127, each key as an account
/// before.
pub const SERVICE: &str = "hersir";

/// The service Hersir saved its secrets under before 0.17.0, still read (`WithOld`, and `OneItem`'s move).
pub const OLD_SERVICE: &str = "gizai";

/// The account of the one keychain item that holds all of Hersir's secrets (HT-127), under `SERVICE`.
pub const ITEM: &str = "secrets";

/// What Gizai says when there is no Secret Service to keep its secrets.
pub const NOT_RUNNING: &str = "No keychain is running (Secret Service): start one, like GNOME Keyring or KeePassXC";

/// What a keychain answers when you said no in its prompt (Deny, Cancel, or a wrong password): `OsKeychain` gives this for
/// macOS's errSecUserCanceled and errSecAuthFailed and the Secret Service's dismissed prompt. A fake can give it too.
pub const DENIED: &str = "The keychain refused: you said no in its prompt";

/// What every secret answers once the keychain said no (`DENIED`), until Try again (`Keychain::try_again`): Hersir Cloud,
/// Bitbucket and the MCP sign-ins show this line.
pub const SAID_NO: &str = "Hersir can't read its secrets: the keychain said no. Allow Hersir in the keychain prompt to use them.";

/// Where Gizai keeps secrets.
pub trait Keychain: Send + Sync {
    /// The secret under `key`; None when there is none.
    fn get(&self, key: &str) -> Result<Option<String>, String>;
    /// Saves `value` under `key`, in place of what was there.
    fn set(&self, key: &str, value: &str) -> Result<(), String>;
    /// Ok when it wasn't there.
    fn delete(&self, key: &str) -> Result<(), String>;
    /// Whether the keychain said no in this process (`SAID_NO`), so nothing asks it again until `try_again`. Never waits:
    /// false while the keychain is being read.
    fn said_no(&self) -> bool {
        false
    }
    /// Try again, after the keychain said no: asks it once more. Ok when the secrets can be read now; `SAID_NO` when it
    /// said no again.
    fn try_again(&self) -> Result<(), String> {
        Ok(())
    }
}

/// A keychain shared: the same as the one it holds. Lets two `OneItem`s use one store, as two starts of Hersir use one
/// keychain.
impl<K: Keychain + ?Sized> Keychain for Arc<K> {
    fn get(&self, key: &str) -> Result<Option<String>, String> {
        (**self).get(key)
    }

    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        (**self).set(key, value)
    }

    fn delete(&self, key: &str) -> Result<(), String> {
        (**self).delete(key)
    }

    fn said_no(&self) -> bool {
        (**self).said_no()
    }

    fn try_again(&self) -> Result<(), String> {
        (**self).try_again()
    }
}

/// The OS keychain (Secret Service on Linux) through the keyring crate: one service (`SERVICE`, `OLD_SERVICE`), the key
/// as the user/account name. Every call asks the keychain: `OneItem` is what reads it once.
#[derive(Debug, Clone, Copy)]
pub struct OsKeychain {
    service: &'static str,
}

impl OsKeychain {
    pub fn new(service: &'static str) -> Self {
        OsKeychain { service }
    }

    fn entry(&self, key: &str) -> Result<keyring::Entry, String> {
        keyring::Entry::new(self.service, key).map_err(os_error)
    }
}

impl Keychain for OsKeychain {
    fn get(&self, key: &str) -> Result<Option<String>, String> {
        match self.entry(key)?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(os_error(e)),
        }
    }

    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        self.entry(key)?.set_password(value).map_err(os_error)
    }

    fn delete(&self, key: &str) -> Result<(), String> {
        match self.entry(key)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(os_error(e)),
        }
    }
}

/// What the OS keychain said, in plain words and never with a value. You saying no in its prompt is `DENIED`.
fn os_error(e: keyring::Error) -> String {
    use keyring::Error as E;
    let reason = match &e {
        E::PlatformFailure(inner) | E::NoStorageAccess(inner) => {
            let said = inner.to_string();
            if not_running(&said) {
                return NOT_RUNNING.to_string();
            }
            if you_said_no(&said, &format!("{inner:?}")) {
                return DENIED.to_string();
            }
            if said.contains("locked") {
                "it is locked: unlock it, then try again".to_string()
            } else {
                said
            }
        }
        E::NoEntry => "nothing is saved under this key".to_string(),
        E::BadEncoding(_) => "what it holds under this key isn't text".to_string(),
        E::TooLong(name, max) => format!("the {name} is longer than its {max} characters"),
        E::Invalid(name, why) => format!("the {name} isn't valid ({why})"),
        E::Ambiguous(items) => format!("it holds {} entries for this key", items.len()),
        other => other.to_string(),
    };
    format!("The keychain refused: {reason}")
}

/// Whether the keychain's error (its text and its Debug) says you said no in its prompt: macOS's errSecUserCanceled
/// (-128, Deny or Cancel) and errSecAuthFailed (-25293, no password), whose Debug names the code (security-framework's
/// `Error { code: -128, .. }`), and the Secret Service's dismissed unlock prompt ("prompt dismissed", "prompt was
/// dismissed").
fn you_said_no(said: &str, debug: &str) -> bool {
    let code = |c: i32| debug.contains(&format!("code: {c},")) || debug.contains(&format!("code: {c} ")) || debug.ends_with(&format!("code: {c}"));
    code(-128) || code(-25293) || said.contains("dismissed")
}

/// Whether the Secret Service error says no keychain is running: no D-Bus session, or nothing that provides
/// org.freedesktop.secrets.
fn not_running(said: &str) -> bool {
    ["no secret service provider", "ServiceUnknown", "was not provided by any", "DBus.Error.Spawn"].iter().any(|s| said.contains(s))
}

/// Hersir's keychain from 0.17.0 up to HT-127 (GA-249): `new` (the service `hersir`) with `old` (`gizai`, before 0.17.0)
/// behind it. A secret found only in `old` is used, and saved in `new` too; it stays in `old`, so an older Hersir still
/// finds it after a downgrade. Saving saves in `new`; deleting deletes in both. Since HT-127 `from_env` gives `OneItem`,
/// which moves these items in once and leaves them as they are.
#[derive(Debug, Default)]
pub struct WithOld<N, O> {
    pub new: N,
    pub old: O,
}

impl<N: Keychain, O: Keychain> Keychain for WithOld<N, O> {
    fn get(&self, key: &str) -> Result<Option<String>, String> {
        if let Some(value) = self.new.get(key)? {
            return Ok(Some(value));
        }
        let Some(value) = self.old.get(key)? else { return Ok(None) };
        // When this fails the secret still works, from `old`, and the next get tries again.
        if let Err(e) = self.new.set(key, &value) {
            eprintln!("hersir: saving a secret under the keychain service {SERVICE} too failed: {e}");
        }
        Ok(Some(value))
    }

    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        self.new.set(key, value)
    }

    fn delete(&self, key: &str) -> Result<(), String> {
        let new = self.new.delete(key);
        let old = self.old.delete(key);
        new.and(old)
    }
}

/// Which of the old items, one per key, are still to move into the one item (HT-127, `OneItem`). The app keeps that in
/// its database, so the move runs once.
pub trait MoveIn: Send + Sync {
    /// The keys still to move in: at the first start every key Hersir knows of, after that the ones that couldn't be read
    /// then; empty once the move is done.
    fn left(&self) -> Result<Vec<String>, String>;
    /// Keeps the keys still to move in: empty means the move is done, and it never runs again.
    fn keep_left(&self, keys: &[String]) -> Result<(), String>;
}

/// What `OneItem` knows in this process.
enum Known {
    /// Nothing read yet.
    Unread,
    /// The one item as read (and as written since), and the keys still to move in from the old items.
    Read { values: BTreeMap<String, String>, left: Vec<String> },
    /// The keychain said no (`DENIED`): every call answers `SAID_NO` without asking, until `try_again`.
    SaidNo,
}

/// All of Hersir's secrets in one keychain item (HT-127): `ITEM` in `store` (the service `hersir`), a JSON object
/// key → value. The first call reads it, and only that call: the others wait for it (one lock around the read) and then
/// answer from memory for as long as the process runs. `set` and `delete` change memory and write the whole item once;
/// a value that is already there writes nothing.
///
/// The move, once: at the first read, the keys `MoveIn::left` names that the item lacks are read from the old items, one
/// per key: in `store` under the key itself (the service `hersir`, 0.17.0 up to HT-127), else in `old` (`gizai`, before
/// 0.17.0). They go into the one item, and the old items stay as they are: an older Hersir after a downgrade still finds
/// them, and deleting them would ask again. A key that couldn't be read stays in `left`, for the next start; one that is
/// in neither is done.
///
/// When the keychain says no (`DENIED`), to the one item or to an old one, that answer is kept: every call answers
/// `SAID_NO` without asking, until `try_again` asks once more. Another error is answered as it is, and the next call asks
/// again.
pub struct OneItem<S, O> {
    /// Where the one item is (under `ITEM`), and the old items of 0.17.0 and later (each under its key).
    pub store: S,
    /// The old items from before 0.17.0, each under its key.
    pub old: O,
    move_in: Option<Arc<dyn MoveIn>>,
    known: Mutex<Known>,
}

impl<S, O> std::fmt::Debug for OneItem<S, O> {
    // Never the values: they are secrets.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let known = match self.known.try_lock() {
            Ok(k) => match *k {
                Known::Unread => "unread",
                Known::Read { .. } => "read",
                Known::SaidNo => "said no",
            },
            Err(_) => "being read",
        };
        f.debug_struct("OneItem").field("known", &known).field("moves_in", &self.move_in.is_some()).finish()
    }
}

impl<S: Keychain, O: Keychain> OneItem<S, O> {
    /// The one item in `store`, with `old` behind it; nothing moves in until `moving`.
    pub fn new(store: S, old: O) -> Self {
        OneItem { store, old, move_in: None, known: Mutex::new(Known::Unread) }
    }

    /// The same, moving the old items `move_in` names into the one item at its first read.
    pub fn moving(mut self, move_in: Arc<dyn MoveIn>) -> Self {
        self.move_in = Some(move_in);
        self
    }

    fn known(&self) -> std::sync::MutexGuard<'_, Known> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The values and the keys still to move in, read first when they weren't yet; `SAID_NO` once the keychain said no.
    /// Called with the lock held, so one read at a time.
    fn ready<'a>(&self, known: &'a mut Known) -> Result<(&'a mut BTreeMap<String, String>, &'a mut Vec<String>), String> {
        if let Known::Unread = known {
            *known = self.read()?;
        }
        match known {
            Known::Read { values, left } => Ok((values, left)),
            Known::SaidNo | Known::Unread => Err(SAID_NO.to_string()),
        }
    }

    /// Reads the one item, then moves the old items in. Another error than `DENIED` leaves nothing known, so the next
    /// call asks again.
    fn read(&self) -> Result<Known, String> {
        let mut values = match self.store.get(ITEM) {
            Ok(Some(text)) => parse(&text)?,
            Ok(None) => BTreeMap::new(),
            Err(e) if e == DENIED => return Ok(Known::SaidNo),
            Err(e) => return Err(e),
        };
        let (left, said_no) = match &self.move_in {
            Some(move_in) => self.move_old(move_in.as_ref(), &mut values),
            None => (vec![], false),
        };
        Ok(if said_no { Known::SaidNo } else { Known::Read { values, left } })
    }

    /// Moves the old items `move_in` still names into `values` and writes the one item once; keeps the keys left (those
    /// that couldn't be read or saved). Whether the keychain said no on the way: then nothing more is asked.
    fn move_old(&self, move_in: &dyn MoveIn, values: &mut BTreeMap<String, String>) -> (Vec<String>, bool) {
        let keys = match move_in.left() {
            Ok(keys) => keys,
            Err(e) => {
                eprintln!("hersir: which secrets to move into the one keychain item can't be read, so they move at the next start: {e}");
                return (vec![], false);
            }
        };
        if keys.is_empty() {
            return (vec![], false);
        }
        let (mut left, mut moved, mut said_no) = (vec![], vec![], false);
        for key in keys {
            // the one item has it already (saved since): it wins, and the old item stays as it is
            if values.contains_key(&key) || left.contains(&key) || moved.contains(&key) {
                continue;
            }
            if said_no {
                left.push(key);
                continue;
            }
            match self.old_value(&key) {
                Ok(Some(value)) => {
                    values.insert(key.clone(), value);
                    moved.push(key);
                }
                Ok(None) => {}
                Err(e) => {
                    if e == DENIED {
                        said_no = true;
                    } else {
                        eprintln!("hersir: the secret {key} couldn't be moved into the one keychain item, so it moves at the next start: {e}");
                    }
                    left.push(key);
                }
            }
        }
        if !moved.is_empty() {
            if let Err(e) = self.write(values) {
                eprintln!("hersir: saving the secrets moved into the one keychain item failed, so they move at the next start: {e}");
                said_no |= e == DENIED;
                left.extend(moved);
            }
        }
        if let Err(e) = move_in.keep_left(&left) {
            eprintln!("hersir: keeping which secrets are still to move into the one keychain item failed: {e}");
        }
        (left, said_no)
    }

    /// An old item's value: in `store` under its key (the service `hersir`), else in `old` (`gizai`).
    fn old_value(&self, key: &str) -> Result<Option<String>, String> {
        if let Some(value) = self.store.get(key)? {
            return Ok(Some(value));
        }
        self.old.get(key)
    }

    /// Writes the one item, all of it.
    fn write(&self, values: &BTreeMap<String, String>) -> Result<(), String> {
        let text = serde_json::to_string(values).map_err(|_| "The keychain refused: Hersir's secrets can't be written".to_string())?;
        self.store.set(ITEM, &text)
    }

    /// Writes `next` as the one item and keeps it in memory; when the keychain says no, nothing more is asked.
    fn save(&self, known: &mut Known, next: BTreeMap<String, String>) -> Result<(), String> {
        match self.write(&next) {
            Ok(()) => {
                if let Known::Read { values, .. } = known {
                    *values = next;
                }
                Ok(())
            }
            Err(e) if e == DENIED => {
                *known = Known::SaidNo;
                Err(SAID_NO.to_string())
            }
            Err(e) => Err(e),
        }
    }

    /// `key` was saved or deleted here: its old item no longer moves in over it.
    fn not_left(&self, known: &mut Known, key: &str) {
        let Known::Read { left, .. } = known else { return };
        let Some(at) = left.iter().position(|k| k == key) else { return };
        left.remove(at);
        if let Some(move_in) = &self.move_in
            && let Err(e) = move_in.keep_left(left)
        {
            eprintln!("hersir: keeping which secrets are still to move into the one keychain item failed: {e}");
        }
    }
}

/// The one item's text as key → value; nothing for an empty one.
fn parse(text: &str) -> Result<BTreeMap<String, String>, String> {
    if text.trim().is_empty() {
        return Ok(BTreeMap::new());
    }
    serde_json::from_str(text)
        .map_err(|_| format!("The keychain refused: Hersir's item in it ({SERVICE}, {ITEM}) isn't a JSON object of texts"))
}

impl<S: Keychain, O: Keychain> Keychain for OneItem<S, O> {
    fn get(&self, key: &str) -> Result<Option<String>, String> {
        let mut known = self.known();
        let (values, _) = self.ready(&mut known)?;
        Ok(values.get(key).cloned())
    }

    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        let mut known = self.known();
        let (values, _) = self.ready(&mut known)?;
        if values.get(key).map(String::as_str) != Some(value) {
            let mut next = values.clone();
            next.insert(key.to_string(), value.to_string());
            self.save(&mut known, next)?;
        }
        self.not_left(&mut known, key);
        Ok(())
    }

    fn delete(&self, key: &str) -> Result<(), String> {
        let mut known = self.known();
        let (values, _) = self.ready(&mut known)?;
        if values.contains_key(key) {
            let mut next = values.clone();
            next.remove(key);
            self.save(&mut known, next)?;
        }
        self.not_left(&mut known, key);
        Ok(())
    }

    fn said_no(&self) -> bool {
        match self.known.try_lock() {
            Ok(known) => matches!(*known, Known::SaidNo),
            Err(TryLockError::Poisoned(p)) => matches!(*p.into_inner(), Known::SaidNo),
            Err(TryLockError::WouldBlock) => false,
        }
    }

    fn try_again(&self) -> Result<(), String> {
        let mut known = self.known();
        if let Known::SaidNo = *known {
            *known = Known::Unread;
        }
        self.ready(&mut known).map(|_| ())
    }
}

/// In memory, for tests.
#[derive(Default)]
pub struct MemoryKeychain {
    values: Mutex<HashMap<String, String>>,
}

impl std::fmt::Debug for MemoryKeychain {
    // Only the keys: the values are secrets.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let values = self.values.lock().unwrap_or_else(PoisonError::into_inner);
        let mut keys: Vec<&String> = values.keys().collect();
        keys.sort();
        f.debug_struct("MemoryKeychain").field("keys", &keys).finish()
    }
}

impl Keychain for MemoryKeychain {
    fn get(&self, key: &str) -> Result<Option<String>, String> {
        Ok(self.values.lock().unwrap_or_else(PoisonError::into_inner).get(key).cloned())
    }

    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        self.values.lock().unwrap_or_else(PoisonError::into_inner).insert(key.to_string(), value.to_string());
        Ok(())
    }

    fn delete(&self, key: &str) -> Result<(), String> {
        self.values.lock().unwrap_or_else(PoisonError::into_inner).remove(key);
        Ok(())
    }
}

/// A JSON file (0600) standing in for the keychain in headless UI tests and QA runs: one object, key → value.
#[derive(Debug)]
pub struct FileKeychain {
    path: PathBuf,
    /// One change at a time within this process.
    lock: Mutex<()>,
}

impl FileKeychain {
    pub fn new(path: PathBuf) -> Self {
        FileKeychain { path, lock: Mutex::new(()) }
    }

    /// Everything in the file; nothing when there is no file yet.
    fn read(&self) -> Result<BTreeMap<String, String>, String> {
        match std::fs::read_to_string(&self.path) {
            Ok(text) if text.trim().is_empty() => Ok(BTreeMap::new()),
            Ok(text) => serde_json::from_str(&text).map_err(|_| self.refused("isn't a JSON object of texts")),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(BTreeMap::new()),
            Err(e) => Err(self.refused(&format!("can't be read ({e})"))),
        }
    }

    /// Writes a new file next to it (0600 from the start) and renames it over the old one, so it is never half written.
    /// Windows has no modes: a file in your own profile inherits its folder's ACL, which lets only you, SYSTEM and
    /// Administrators read it.
    fn write(&self, values: &BTreeMap<String, String>) -> Result<(), String> {
        let text = serde_json::to_string_pretty(values).map_err(|_| self.refused("can't be written"))?;
        if let Some(dir) = self.path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).map_err(|e| self.refused(&format!("has no folder ({e})")))?;
        }
        let mut name = self.path.file_name().unwrap_or_default().to_os_string();
        name.push(format!(".{}.new", std::process::id()));
        let new = self.path.with_file_name(name);
        let _ = std::fs::remove_file(&new);
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        options.mode(0o600);
        let written = options.open(&new)
            .and_then(|mut f| f.write_all(text.as_bytes()).and_then(|()| f.sync_all()))
            .and_then(|()| std::fs::rename(&new, &self.path));
        written.map_err(|e| {
            let _ = std::fs::remove_file(&new);
            self.refused(&format!("can't be written ({e})"))
        })
    }

    fn refused(&self, why: &str) -> String {
        format!("The keychain refused: its test file {} {why}", self.path.display())
    }

    /// Reads the file, changes it with `change` and writes it back when `change` says it changed.
    fn change(&self, change: impl FnOnce(&mut BTreeMap<String, String>) -> bool) -> Result<(), String> {
        let _one_at_a_time = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        let mut values = self.read()?;
        if change(&mut values) {
            self.write(&values)?;
        }
        Ok(())
    }
}

impl Keychain for FileKeychain {
    fn get(&self, key: &str) -> Result<Option<String>, String> {
        let _one_at_a_time = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(self.read()?.remove(key))
    }

    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        self.change(|values| {
            values.insert(key.to_string(), value.to_string());
            true
        })
    }

    fn delete(&self, key: &str) -> Result<(), String> {
        self.change(|values| values.remove(key).is_some())
    }
}

/// The file that stands in for the keychain: HERSIR_FAKE_KEYCHAIN=<file> (or GIZAI_FAKE_KEYCHAIN) in a debug build, for
/// headless UI tests and QA runs. A release build never reads them (GA-370): None, so it always uses the system's
/// keychain.
pub fn fake_file() -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    {
        crate::env::var_os("HERSIR_FAKE_KEYCHAIN").filter(|path| !path.is_empty()).map(PathBuf::from)
    }
    #[cfg(not(debug_assertions))]
    {
        None
    }
}

/// `fake_file` → FileKeychain, else the OS keychain's one item (`OneItem`: the service `hersir`, the account `secrets`),
/// with nothing moved in from the old items (`from_env_moving` moves them).
pub fn from_env() -> Arc<dyn Keychain> {
    from_env_moving(None)
}

/// `fake_file` → FileKeychain, else the OS keychain's one item (`OneItem`), moving the old items `move_in` names into it
/// at its first read: the service `hersir` holds the one item and the old items of 0.17.0 and later, `gizai` the older
/// ones. Nothing asks the keychain until the first secret is wanted.
pub fn from_env_moving(move_in: Option<Arc<dyn MoveIn>>) -> Arc<dyn Keychain> {
    match fake_file() {
        Some(path) => Arc::new(FileKeychain::new(path)),
        None => {
            let one = OneItem::new(OsKeychain::new(SERVICE), OsKeychain::new(OLD_SERVICE));
            Arc::new(match move_in {
                Some(move_in) => one.moving(move_in),
                None => one,
            })
        }
    }
}
