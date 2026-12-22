//! One SQLite connection owned by the app writes. Every write runs in one IMMEDIATE transaction
//! and appends to `changes` (the activity feed, audit log and future sync oplog). Reads of a database file go through a
//! few read-only connections of their own (`READERS`), so they go on while a write runs (WAL lets one writer and many
//! readers work at the same time, each on its own connection).
//!
//! GA-344: every write goes through `Db::write`, whoever makes it (a tool, a Tauri command, a run or gizai-core itself),
//! so the change counter is kept here: the `seq` of the newest row in `changes` (`Db::change_seq`). `feed` reads the cards
//! that changed after a counter.
use crate::{ids, Result};
use rusqlite::{Connection, OpenFlags, Transaction, TransactionBehavior};
use rusqlite_migration::{M, Migrations};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::sync::atomic::{AtomicI64, AtomicU32, AtomicU64, Ordering};

pub const SCHEMA_VERSION: i64 = 35;

/// The read-only connections a database file gets for `read`: reads beside the writer and beside each other (a board
/// check's long read doesn't hold up the window's lists).
pub const READERS: usize = 4;

pub struct Db {
    /// The read-only connections for `read`; None in memory (an in-memory database is one connection's own), or when
    /// they couldn't be opened: then reads take turns with writes on `conn`, as before. Declared before `conn`, so they
    /// close first and the writer, closing last, folds the WAL back into the database file as before.
    readers: Option<Readers>,
    conn: Mutex<Connection>,
    device_id: String,
    counter: AtomicU32,
    /// GA-344: the change counter (`change_seq`): the `seq` of the newest row in `changes`, read when the database opens
    /// and moved on by each write that commits a change.
    seq: AtomicI64,
    /// The folder the database file is in (Gizai's data folder); None in memory.
    dir: Option<PathBuf>,
    /// HT-11: how many chat message rows reads and writes of this database have read so far (`message_rows_read`).
    message_rows: AtomicU64,
}

thread_local! {
    /// HT-11: the chat message rows read on this thread since a read or write of a `Db` last ended (`count_message_rows`).
    static MESSAGE_ROWS: Cell<u64> = const { Cell::new(0) };
}

/// HT-11: a query read `n` chat message rows. The chat's queries call it for each row they read; the read or write it runs
/// in adds them to its database's count (`Db::message_rows_read`) when it ends.
pub(crate) fn count_message_rows(n: u64) {
    MESSAGE_ROWS.with(|c| c.set(c.get() + n));
}

/// The read-only connections not in use now, and a wake-up for a read that waits for one.
struct Readers {
    free: Mutex<Vec<Connection>>,
    returned: Condvar,
}

impl Readers {
    /// `READERS` read-only connections to the database file at `path`, which the writer has open in WAL mode.
    fn open(path: &Path) -> Result<Readers> {
        let mut free = Vec::with_capacity(READERS);
        for _ in 0..READERS {
            let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
            conn.busy_timeout(std::time::Duration::from_secs(5))?;
            // as the writer has them, so a read sees the same settings (PRAGMA foreign_keys says 1)
            conn.pragma_update(None, "foreign_keys", "ON")?;
            free.push(conn);
        }
        Ok(Readers { free: Mutex::new(free), returned: Condvar::new() })
    }

    /// A free connection, waiting for one when all are in use. It goes back when the `Reader` is dropped, also when the
    /// read panicked.
    fn take(&self) -> Reader<'_> {
        let mut free = lock(&self.free);
        loop {
            if let Some(conn) = free.pop() {
                return Reader { readers: self, conn: Some(conn) };
            }
            free = self.returned.wait(free).unwrap_or_else(|p| p.into_inner());
        }
    }
}

/// A connection taken from `Readers`, given back when dropped.
struct Reader<'a> {
    readers: &'a Readers,
    conn: Option<Connection>,
}

impl Drop for Reader<'_> {
    fn drop(&mut self) {
        if let Some(conn) = self.conn.take() {
            lock(&self.readers.free).push(conn);
            self.readers.returned.notify_one();
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

fn migrations() -> Migrations<'static> {
    Migrations::new(vec![
        M::up(include_str!("../migrations/0001_init.sql")),
        M::up(include_str!("../migrations/0002_agents.sql")),
        M::up(include_str!("../migrations/0003_chat.sql")),
        M::up(include_str!("../migrations/0004_effort.sql")),
        M::up(include_str!("../migrations/0005_pull_requests.sql")),
        M::up(include_str!("../migrations/0006_worktree_prepare.sql")),
        M::up(include_str!("../migrations/0007_card_flow.sql")),
        M::up(include_str!("../migrations/0008_board_check.sql")),
        M::up(include_str!("../migrations/0009_agent_folders.sql")),
        M::up(include_str!("../migrations/0010_run_refusals.sql")),
        M::up(include_str!("../migrations/0011_column_agents.sql")),
        M::up(include_str!("../migrations/0012_chat_runs_on.sql")),
        M::up_with_hook(include_str!("../migrations/0013_bitbucket.sql"), bitbucket_links),
        M::up(include_str!("../migrations/0014_memory.sql")),
        M::up(include_str!("../migrations/0015_lead_merges.sql")),
        M::up(include_str!("../migrations/0016_memory_groups.sql")),
        M::up(include_str!("../migrations/0017_pending_actions.sql")),
        M::up(include_str!("../migrations/0018_indexes.sql")),
        M::up(include_str!("../migrations/0019_screenshots.sql")),
        M::up(include_str!("../migrations/0020_test_runs_at_once.sql")),
        M::up(include_str!("../migrations/0021_builds_on.sql")),
        M::up(include_str!("../migrations/0022_outside_marks.sql")),
        M::up(include_str!("../migrations/0023_queued_meta.sql")),
        M::up(include_str!("../migrations/0024_dev_docs.sql")),
        M::up(include_str!("../migrations/0025_docs_records.sql")),
        M::up(include_str!("../migrations/0026_remote.sql")),
        M::up(include_str!("../migrations/0027_hersir_result.sql")),
        M::up(include_str!("../migrations/0028_waiting_items.sql")),
        M::up_with_hook(include_str!("../migrations/0029_one_long_chat.sql"), crate::chat::fill_chat_cards),
        M::up(include_str!("../migrations/0030_search.sql")),
        M::up(include_str!("../migrations/0031_coordinators.sql")),
        M::up_with_hook(include_str!("../migrations/0032_runs_on.sql"), crate::runs_on::upgrade),
        // HT-111: feature batches
        M::up(include_str!("../migrations/0033_batches.sql")),
        // HT-136: Hersir Cloud Teams, phase 2: workspaces open here, shared projects, the outbox, run summaries
        M::up(include_str!("../migrations/0034_teams.sql")),
        // HT-155: a project's website, what its page said and its icon
        M::up(include_str!("../migrations/0035_project_website.sql")),
    ])
}

/// 0013: a Bitbucket link saved before Gizai knew Bitbucket (as a plain git URL, perhaps a page link git can't fetch
/// from) gets its tidy form and provider, as saving it now would give it. Other links stay as they are.
fn bitbucket_links(tx: &Transaction) -> rusqlite_migration::HookResult {
    let rows: Vec<(String, String)> = {
        let mut st = tx.prepare("SELECT id, remote_url FROM repos WHERE provider = 'git' AND remote_url LIKE '%bitbucket.org%'")?;
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?
    };
    for (id, url) in rows {
        if let Ok(Some(link)) = crate::repo_url::normalize(&url) && link.provider == "bitbucket" {
            tx.execute("UPDATE repos SET remote_url=?2, provider='bitbucket', owner=?3, name=?4 WHERE id=?1",
                       rusqlite::params![id, link.url, link.owner, link.name])?;
        }
    }
    Ok(())
}

/// Snapshots kept per folder; older ones are removed.
const KEEP_SNAPSHOTS: usize = 20;

/// "20261007-111502-123" for a snapshot's name, in local time (the TZ variable, else the system's time zone): reads like
/// a date on your clock, and sorts like time (except in the hour a clock goes back).
pub fn stamp(ms: i64) -> String {
    let ms = ms + local_offset_secs(ms) * 1000;
    let days = ms.div_euclid(86_400_000);
    let rem = ms.rem_euclid(86_400_000);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}{m:02}{d:02}-{:02}{:02}{:02}-{:03}", rem / 3_600_000, rem / 60_000 % 60, rem / 1000 % 60, rem % 1000)
}

#[cfg(unix)]
unsafe extern "C" {
    /// POSIX: the C library reads TZ again (the libc crate has no binding for it on Linux).
    fn tzset();
}

/// How far local time is ahead of UTC at `ms`, in seconds (summer time included); 0 when the C library can't say.
#[cfg(unix)]
pub(crate) fn local_offset_secs(ms: i64) -> i64 {
    let t = ms.div_euclid(1000) as libc::time_t;
    // SAFETY: tzset only updates the C library's time zone; localtime_r writes nothing but `tm`, which is ours.
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        tzset();
        if libc::localtime_r(&t, &mut tm).is_null() { 0 } else { tm.tm_gmtoff as i64 }
    }
}

/// How far local time is ahead of UTC at `ms`, in seconds (summer time included), by Windows' own time zone setting
/// (TZ isn't read there): the instant turned into local time and back into a count. 0 when Windows can't say.
#[cfg(windows)]
pub(crate) fn local_offset_secs(ms: i64) -> i64 {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime};
    // a FILETIME counts 100 ns since 1601-01-01 UTC, 11644473600 s before 1970
    let Some(ticks) = ms.div_euclid(1000).checked_add(11_644_473_600).and_then(|s| s.checked_mul(10_000_000)).filter(|t| *t >= 0) else {
        return 0;
    };
    let utc_ft = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    // SAFETY: each call only reads and writes the structs here, which are ours (a null time zone: the one in effect).
    unsafe {
        let mut utc: SYSTEMTIME = std::mem::zeroed();
        let mut local: SYSTEMTIME = std::mem::zeroed();
        let mut local_ft: FILETIME = std::mem::zeroed();
        if FileTimeToSystemTime(&utc_ft, &mut utc) == 0
            || SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) == 0
            || SystemTimeToFileTime(&local, &mut local_ft) == 0
        {
            return 0;
        }
        let local_ticks = ((local_ft.dwHighDateTime as i64) << 32) | local_ft.dwLowDateTime as i64;
        (local_ticks - ticks) / 10_000_000
    }
}

/// GA-434: what a snapshot's file name in a `backups/` folder starts with: `hersir-` for the ones Hersir makes now,
/// `gizai-` for those an older Hersir made. Both are listed, count toward the newest `KEEP_SNAPSHOTS` and restore alike.
pub const SNAPSHOT_PREFIXES: [&str; 2] = ["hersir-", "gizai-"];

/// Whether `name` is a snapshot's file name, `hersir-<label>-<time>.db` or `gizai-<label>-<time>.db` (`SNAPSHOT_PREFIXES`).
pub fn is_snapshot_name(name: &str) -> bool {
    name.ends_with(".db") && SNAPSHOT_PREFIXES.iter().any(|prefix| name.starts_with(prefix))
}

/// A complete, consistent copy of the database at `src` (`VACUUM INTO`, safe while Hersir has it open) as
/// `dest_dir/hersir-<label>-<time>.db`. Keeps the newest 20 snapshots in that folder, older ones named `gizai-` included
/// (`is_snapshot_name`). Never migrates `src`.
pub fn snapshot(src: &Path, dest_dir: &Path, label: &str) -> Result<std::path::PathBuf> {
    std::fs::create_dir_all(dest_dir)?;
    let mut dest = dest_dir.join(format!("hersir-{label}-{}.db", stamp(ids::now_ms())));
    let mut n = 2;
    while dest.exists() {
        dest = dest_dir.join(format!("hersir-{label}-{}-{n}.db", stamp(ids::now_ms())));
        n += 1;
    }
    let conn = Connection::open(src)?;
    conn.busy_timeout(std::time::Duration::from_secs(10))?;
    conn.execute("VACUUM INTO ?1", [dest.to_string_lossy().as_ref()])?;
    drop(conn);
    let mut snaps: Vec<(std::time::SystemTime, std::path::PathBuf)> = std::fs::read_dir(dest_dir)?
        .filter_map(|e| e.ok())
        .filter(|e| is_snapshot_name(&e.file_name().to_string_lossy()))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    snaps.sort();
    if snaps.len() > KEEP_SNAPSHOTS {
        for (_, old) in &snaps[..snaps.len() - KEEP_SNAPSHOTS] {
            let _ = std::fs::remove_file(old);
        }
    }
    Ok(dest)
}

impl Db {
    pub fn open(path: &Path) -> Result<Db> {
        // A database made by an older Gizai is copied before its schema is upgraded (backups/ next to it).
        if path.exists() {
            let version: i64 = Connection::open(path)?.query_row("PRAGMA user_version", [], |r| r.get(0))?;
            if version > 0 && version < SCHEMA_VERSION {
                let dir = path.parent().unwrap_or(Path::new(".")).join("backups");
                snapshot(path, &dir, &format!("before-v{SCHEMA_VERSION}"))?;
            }
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        let mut db = Self::init(conn)?;
        db.dir = path.parent().map(|d| std::path::absolute(d).unwrap_or_else(|_| d.to_path_buf()));
        // The query planner's statistics for every table that needs them, as SQLite advises for a connection that has just
        // opened; the daily housekeeping keeps them fresh (`optimize`). A failure only costs plans: Gizai opens anyway.
        if let Err(e) = lock(&db.conn).execute_batch("PRAGMA optimize=0x10002") {
            eprintln!("hersir: PRAGMA optimize at open failed: {e}");
        }
        // After the migrations and the statistics: the readers see the schema as it is now.
        db.readers = match Readers::open(path) {
            Ok(r) => Some(r),
            Err(e) => {
                eprintln!("hersir: the database's read connections couldn't open, so reads wait for writes: {e}");
                None
            }
        };
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Db> {
        Self::init(Connection::open_in_memory()?)
    }

    /// The folder the database file is in: Gizai's data folder (None for a database in memory).
    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    /// This computer's id: its `devices` row with `is_self = 1`.
    pub fn device_id(&self) -> &str {
        &self.device_id
    }

    fn init(mut conn: Connection) -> Result<Db> {
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        // Foreign keys are off while the schema is upgraded: a migration that changes a CHECK rebuilds its table (SQLite's
        // way), and the old table's rows must be dropped while other tables still point at them. The rebuild keeps every id.
        conn.pragma_update(None, "foreign_keys", "OFF")?;
        migrations().to_latest(&mut conn)?;
        // HT-11: rows a migration read (0029 fills chat_cards) count for no read
        MESSAGE_ROWS.with(|c| c.set(0));
        conn.pragma_update(None, "foreign_keys", "ON")?;
        // HT-136: the capture of shared projects' changes into cloud_outbox, made from the sharing schema (TEMP triggers on
        // this, the writer's, connection: never in the file)
        crate::cloud_share::install_capture(&conn)?;
        let me: Option<(String, String)> = conn
            .query_row("SELECT id, name FROM devices WHERE is_self = 1 LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?)))
            .ok();
        let device_id = match me {
            Some((id, name)) => {
                // GA-386: a computer Hersir called "this machine" (it started without $HOSTNAME), or nothing, gets its own
                // name now; a name the person set stays
                if crate::devices::needs_name(&name) {
                    conn.execute("UPDATE devices SET name = ?2 WHERE id = ?1", rusqlite::params![id, crate::devices::new_name()])?;
                }
                id
            }
            None => {
                let id = ids::new_id();
                // GA-386: the computer's own name (macOS's Computer Name, the host name, COMPUTERNAME), not $HOSTNAME
                let name = crate::devices::new_name();
                conn.execute(
                    "INSERT INTO devices(id, created_at, name, is_self) VALUES (?1, ?2, ?3, 1)",
                    rusqlite::params![id, ids::now_ms(), name],
                )?;
                id
            }
        };
        let seq: i64 = conn.query_row("SELECT COALESCE(max(seq), 0) FROM changes", [], |r| r.get(0))?;
        Ok(Db { conn: Mutex::new(conn), readers: None, device_id, counter: AtomicU32::new(0), seq: AtomicI64::new(seq), dir: None,
                message_rows: AtomicU64::new(0) })
    }

    /// GA-344: the change counter: the `seq` of the newest change this database has (0 for none). Every write that logs a
    /// change (`Writer::insert`, `update`, `delete`) moves it on when it commits, whoever made the write; a write that
    /// logs nothing leaves it where it is. It only grows while Gizai runs; a restored backup may start it lower.
    pub fn change_seq(&self) -> i64 {
        self.seq.load(Ordering::SeqCst)
    }

    /// Reads with `f`. On a database file it runs on one of the read-only connections, beside a write that is under way
    /// and beside other reads, in one transaction: it sees the database as it was when it began, and a write that commits
    /// meanwhile doesn't show halfway through (as when reads and writes took turns). So `f` can't write: that is `write`.
    /// In memory it takes turns with writes on the one connection.
    pub fn read<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let Some(readers) = &self.readers else {
            let conn = lock(&self.conn);
            let out = f(&conn);
            self.take_message_rows();
            return out;
        };
        let mut reader = readers.take();
        let conn = reader.conn.as_mut().expect("a reader holds its connection until dropped");
        let tx = conn.transaction_with_behavior(TransactionBehavior::Deferred)?;
        let out = f(&tx);
        // it only read: the transaction ends with nothing to keep (dropping it rolls back)
        drop(tx);
        self.take_message_rows();
        out
    }

    /// HT-11: how many chat message rows the reads and writes of this database have read since it opened: each row a query of
    /// `chat` read (its own, a page, a turn's messages, the hand-over's), deleted ones it passed over included. Counted in
    /// memory only, so a test can measure what opening a chat or sending a message reads.
    pub fn message_rows_read(&self) -> u64 {
        self.message_rows.load(Ordering::SeqCst)
    }

    /// Adds the message rows this thread's read or write read (`count_message_rows`) to this database's count.
    fn take_message_rows(&self) {
        let n = MESSAGE_ROWS.with(|c| c.replace(0));
        if n > 0 {
            self.message_rows.fetch_add(n, Ordering::SeqCst);
        }
    }

    /// SQLite's `PRAGMA optimize` on the writer: it gathers the query planner's statistics again (ANALYZE) for the tables
    /// that have changed much since (the daily housekeeping). Quick when nothing has.
    pub fn optimize(&self) -> Result<()> {
        lock(&self.conn).execute_batch("PRAGMA optimize")?;
        Ok(())
    }

    pub fn write<T>(&self, actor: Option<&str>, f: impl FnOnce(&mut Writer) -> Result<T>) -> Result<T> {
        let mut conn = lock(&self.conn);
        let (out, logged) = {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let mut w = Writer {
                tx,
                actor: actor.map(str::to_string),
                run_id: None,
                device_id: &self.device_id,
                counter: &self.counter,
                logged: Cell::new(false),
            };
            let out = f(&mut w);
            self.take_message_rows();
            let out = out?;
            let logged = w.logged.get();
            w.tx.commit()?;
            (out, logged)
        };
        // GA-344: the counter moves on once the write is in, so a read after this sees every change up to it. From the
        // table, not the rows the write added: a savepoint the write rolled back (`tasks::each`) took its changes with it,
        // and their `seq` goes to the next change.
        if logged && let Ok(seq) = conn.query_row("SELECT COALESCE(max(seq), 0) FROM changes", [], |r| r.get::<_, i64>(0)) {
            self.seq.fetch_max(seq, Ordering::SeqCst);
        }
        Ok(out)
    }
}

pub struct Writer<'a> {
    tx: Transaction<'a>,
    actor: Option<String>,
    run_id: Option<String>,
    device_id: &'a str,
    counter: &'a AtomicU32,
    /// GA-344: this write logged a change, so the change counter moves on when it commits (`Db::change_seq`).
    logged: Cell<bool>,
}

impl Writer<'_> {
    pub fn conn(&self) -> &Transaction<'_> {
        &self.tx
    }

    pub fn actor(&self) -> Option<&str> {
        self.actor.as_deref()
    }

    /// Attribute the following changes to an agent run.
    pub fn set_run(&mut self, run_id: &str) {
        self.run_id = Some(run_id.to_string());
    }

    pub fn insert(&self, table: &str, row_id: &str, diff: serde_json::Value) -> Result<()> {
        self.change(table, row_id, "insert", Some(diff))
    }

    pub fn update(&self, table: &str, row_id: &str, diff: serde_json::Value) -> Result<()> {
        self.change(table, row_id, "update", Some(diff))
    }

    pub fn delete(&self, table: &str, row_id: &str) -> Result<()> {
        self.change(table, row_id, "delete", None)
    }

    /// HT-171: a change in the log by `actor` instead of this write's own: another member's change of a shared project,
    /// pulled from Hersir Cloud, is theirs in the card's activity. `op`: insert, update or delete.
    pub fn change_by(&self, actor: Option<&str>, table: &str, row_id: &str, op: &str, diff: Option<serde_json::Value>) -> Result<()> {
        self.log(actor, table, row_id, op, diff)
    }

    fn change(&self, table: &str, row_id: &str, op: &str, diff: Option<serde_json::Value>) -> Result<()> {
        self.log(self.actor.as_deref(), table, row_id, op, diff)
    }

    fn log(&self, actor: Option<&str>, table: &str, row_id: &str, op: &str, diff: Option<serde_json::Value>) -> Result<()> {
        let now = ids::now_ms();
        let n = self.counter.fetch_add(1, Ordering::SeqCst) % 10_000;
        let hlc = format!("{now}-{n:04}-{}", &self.device_id[..8.min(self.device_id.len())]);
        self.tx.execute(
            "INSERT INTO changes(id, hlc, device_id, actor_id, run_id, table_name, row_id, op, diff_json, schema_version)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            rusqlite::params![
                ids::new_id(), hlc, self.device_id, actor, self.run_id, table, row_id, op,
                diff.map(|d| d.to_string()), SCHEMA_VERSION
            ],
        )?;
        self.logged.set(true);
        Ok(())
    }
}
