//! Where Hersir keeps its data and where its socket is, for every program that needs them (GA-404): Hersir itself
//! (`gizai_lib` re-exports these where they were before), and a client of it, which finds the Hersir running on this
//! computer by them without linking Hersir. Also the names of the client API's contract (C1): its protocol and the
//! terminal key's place in the keychain.
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// The client API's protocol (contract C1), as a client's hello names it: `{"token", "protocol", "app"}`. A hello
/// without `protocol` is MCP.
pub const CLIENT_PROTOCOL: &str = "hersir-client/1";

/// The keychain service the terminal key is under (C1): the account is `terminal_key_account`.
pub const TERMINAL_KEY_SERVICE: &str = "Hersir";

/// The terminal key's keychain account for a data folder (C1): `terminal:` and its `data_dir_key`.
pub fn terminal_key_account(data_dir: &Path) -> String {
    format!("terminal:{}", data_dir_key(data_dir))
}

/// The value of Hersir's variable `name` (`HERSIR_…`), else of its name before 0.17.0 (`GIZAI_…`), as
/// `gizai_agents::env::var` reads it: the `HERSIR_` one when it is set and not empty, else the `GIZAI_` one when that is
/// set, else what the `HERSIR_` one holds. None when it isn't valid Unicode.
fn hersir_var(name: &str) -> Option<String> {
    let new = std::env::var_os(name);
    let value = match new {
        Some(v) if !v.is_empty() => Some(v),
        _ => name.strip_prefix("HERSIR_").and_then(|rest| std::env::var_os(format!("GIZAI_{rest}"))).or(new),
    };
    value.and_then(|v| v.into_string().ok())
}

/// The data folder: HERSIR_DATA_DIR, else GIZAI_DATA_DIR, else the usual one (`default_data_dir`).
pub fn data_dir() -> PathBuf {
    match hersir_var("HERSIR_DATA_DIR") {
        Some(d) if !d.is_empty() => d.into(),
        _ => default_data_dir(),
    }
}

/// The data of the Hersir you use (GA-249): the `hersir` folder when it exists, else the `gizai` folder of a version
/// before 0.17.0 when it holds Hersir's data (its gizai.db), else a new `hersir` folder (`data_dir_names`). Nothing is
/// moved or copied: an install whose data is in the gizai folder keeps it there.
pub fn default_data_dir() -> PathBuf {
    let [new, old] = data_dir_names();
    if !new.exists() && old.join("gizai.db").is_file() { old } else { new }
}

/// The usual data folder's two names, Hersir's and the one before 0.17.0: `$XDG_DATA_HOME/hersir` and `…/gizai`, else
/// `~/.local/share/hersir` and `…/gizai`. On macOS `~/Library/Application Support/Hersir` and `…/Gizai`, on Windows
/// `%APPDATA%\Hersir` and `%APPDATA%\Gizai`.
pub fn data_dir_names() -> [PathBuf; 2] {
    #[cfg(target_os = "macos")]
    {
        let home = PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into()));
        return [home.join("Library/Application Support/Hersir"), home.join("Library/Application Support/Gizai")];
    }
    // Windows has no HOME: APPDATA is <your profile>\AppData\Roaming
    #[cfg(windows)]
    {
        let base = std::env::var_os("APPDATA").filter(|a| !a.is_empty()).map(PathBuf::from)
            .unwrap_or_else(|| std::env::home_dir().unwrap_or_else(|| ".".into()).join("AppData").join("Roaming"));
        return [base.join("Hersir"), base.join("Gizai")];
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let base = std::env::var("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into())).join(".local/share"));
        [base.join("hersir"), base.join("gizai")]
    }
}

/// sha256 of a string, as 64 hex characters (as `gizai_core::tokens::sha256_hex`).
fn sha256_hex(s: &str) -> String {
    Sha256::digest(s.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// 12 hex characters naming a data folder (the same folder however it is spelled).
pub fn data_dir_key(dir: &Path) -> String {
    let canon = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    sha256_hex(&canon.to_string_lossy())[..12].to_string()
}

/// Where Hersir listens for a data folder: `$XDG_RUNTIME_DIR/gizai/<12 hex of sha256(data dir)>.sock`, else
/// `<data dir>/mcp.sock` (so on macOS, which has no XDG_RUNTIME_DIR). Per data dir, so a test Hersir with its own data
/// never touches the socket of the Hersir you use.
#[cfg(unix)]
pub fn socket_path(data_dir: &Path) -> PathBuf {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|p| p.is_dir());
    socket_path_in(runtime.as_deref(), data_dir)
}

/// Windows: the named pipe `\\.\pipe\gizai-<8 hex of sha256(the user's SID)>-<12 hex of sha256(data dir)>`. Pipe names
/// are shared by everyone on the PC, so the user is in it too; per data dir like the socket.
#[cfg(windows)]
pub fn socket_path(data_dir: &Path) -> PathBuf {
    let user = crate::pipe::User::current().and_then(|u| u.sid_string()).unwrap_or_else(|_| std::env::var("USERNAME").unwrap_or_default());
    let user = sha256_hex(&user);
    PathBuf::from(format!(r"\\.\pipe\gizai-{}-{}", &user[..8], data_dir_key(data_dir)))
}

/// Unix socket paths must fit in 108 bytes (104 on macOS); stay well under.
#[cfg(unix)]
const MAX_SOCKET_PATH: usize = 100;

/// `socket_path` with the runtime folder given (None: there is none).
#[cfg(unix)]
pub fn socket_path_in(runtime_dir: Option<&Path>, data_dir: &Path) -> PathBuf {
    let name = format!("{}.sock", data_dir_key(data_dir));
    let wanted = match runtime_dir {
        Some(run) => run.join("gizai").join(&name),
        None => data_dir.join("mcp.sock"),
    };
    if wanted.as_os_str().len() < MAX_SOCKET_PATH {
        return wanted;
    }
    // Too long for a socket: a private folder in the temp dir, still one socket per data dir.
    // SAFETY: getuid has no preconditions.
    let uid = unsafe { libc::getuid() };
    std::env::temp_dir().join(format!("gizai-{uid}")).join(name)
}
