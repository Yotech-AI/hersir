//! Opening Hersir's data: the data folder and its lock, the database with what a start puts right in it, the housekeeping,
//! and a snapshot of it (`hersir --backup`).
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use gizai_core::db::Db;
use gizai_mcp::default_data_dir;

use crate::{App, AppState, app, backups, changes, chat, chief_terminal, client, clis, cloud, code, editor, github, mcp, notifications, onboarding, pasted,
            pending, pulls, remote, restore, run_memory, runs, stream, update};

/// A short name shown in the window title and sidebar when Gizai runs on data other than the usual folder.
pub fn data_label(dir: &std::path::Path) -> Option<String> {
    if dir == default_data_dir() {
        return None;
    }
    Some(dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| dir.display().to_string()))
}

/// Your login name with a capital (USER; USERNAME on Windows), else "You".
fn display_name() -> String {
    #[cfg(not(windows))]
    const USER: &str = "USER";
    #[cfg(windows)]
    const USER: &str = "USERNAME";
    let user = std::env::var(USER).unwrap_or_else(|_| "You".into());
    let mut c = user.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => "You".into(),
    }
}

/// The data folder `dir`, made when it is missing, and its lock (`lock_data_dir`).
pub fn take_data_dir(dir: &std::path::Path) -> Result<std::fs::File, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("can't create {}: {e}", dir.display()))?;
    lock_data_dir(dir)
}

/// One Gizai per data folder: a second one would treat the first one's running agents as left behind and stop
/// them, and take over its chat socket. An exclusive lock on `<dir>/gizai.lock`, released when Gizai exits.
pub fn lock_data_dir(dir: &std::path::Path) -> Result<std::fs::File, String> {
    let f = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join("gizai.lock"))
        .map_err(|e| format!("can't open the lock in {}: {e}", dir.display()))?;
    // flock(LOCK_EX | LOCK_NB) on Linux and macOS, LockFileEx on Windows; any failure counts as taken, as before
    if f.try_lock().is_err() {
        return Err(format!("Hersir is already running with the data in {}", dir.display()));
    }
    Ok(f)
}

/// A snapshot of the data in `dir` (its database, consistent even while Hersir runs) in `dir/backups`, named
/// `hersir-<label>-<time>.db` (GA-434; `gizai-` before, `db::SNAPSHOT_PREFIXES`).
pub fn backup_data_dir(dir: &std::path::Path, label: &str) -> Result<PathBuf, String> {
    if label.is_empty() || !label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(format!("a backup name is letters, digits and dashes, not {label:?}"));
    }
    let db = dir.join("gizai.db");
    if !db.exists() {
        return Err(format!("no Hersir data in {}", dir.display()));
    }
    gizai_core::db::snapshot(&db, &dir.join("backups"), label).map_err(|e| e.to_string())
}

/// GA-322: each project's card worktrees (`<data dir>/worktrees/<KEY>`) belong to its linked repository, so Hersir's git
/// in them gets its git folders from that repository (`worktree::card_folder`); a card's start says so again
/// (`worktree::ensure_on`), for a project linked or relinked since.
fn card_folders(db: &Db, dir: &std::path::Path) {
    for p in gizai_core::projects::list(db).unwrap_or_default() {
        if let Some(repo) = p.repo_path.as_deref().map(str::trim).filter(|r| !r.is_empty()) {
            gizai_agents::worktree::card_folder(&dir.join("worktrees").join(&p.key), std::path::Path::new(repo));
        }
    }
}

/// Housekeeping (README → Your data): the chat tools' dead tokens, and the run and chat logs in `dir` older than 30 days,
/// go; then old screenshots, as Settings → Agents and runs → Screenshots says, and the blobs no row uses any more
/// (GA-182); and files from other devices after 24 hours (GA-374, also every hour: `remote::sweep_now_and_then`). When
/// Gizai starts (`open_state`) and once a day while it runs.
pub fn housekeeping(db: &Db, dir: &std::path::Path) {
    let now = gizai_core::ids::now_ms();
    match gizai_core::housekeeping::run(db, dir, now) {
        Ok(p) if p.logs + p.tokens > 0 => eprintln!("hersir: housekeeping removed {} old logs and {} old tokens", p.logs, p.tokens),
        Ok(_) => {}
        Err(e) => eprintln!("hersir: housekeeping failed: {e}"),
    }
    match gizai_core::housekeeping::clear_screenshots(db, dir, now) {
        Ok(c) if c.sets + c.blobs > 0 => {
            eprintln!("hersir: housekeeping removed {} old screenshot sets ({} screenshots) and {} unused files", c.sets, c.screenshots, c.blobs)
        }
        Ok(_) => {}
        Err(e) => eprintln!("hersir: clearing old screenshots failed: {e}"),
    }
    // files from other devices, and other computers' files opened here, after 24 hours (GA-374)
    let n = remote::files::sweep_uploads(dir, now);
    if n > 0 {
        eprintln!("hersir: housekeeping removed {n} files from other devices after 24 hours");
    }
}

/// Opens (and on first start seeds) the database in `dir`. Runs a previous Gizai left behind are marked interrupted.
/// A first start is a new install: it gets the five default agents, on Codex when only Codex is installed
/// (`gizai_core::seed::ensure_seed_with_agents`), and the onboarding waits (`onboarding`), unless
/// HERSIR_SKIP_ONBOARDING=1.
pub fn open_state(dir: PathBuf, notify: Arc<dyn Fn(runs::Note) + Send + Sync>) -> Result<AppState, String> {
    open_data(dir, notify, true, None)
}

/// `open_state` for the program `app`, which holds the data folder's lock already (`take_data_dir`): what changes goes to its
/// window (`app::ui_notifier`), and its notifications show on the desktop.
pub fn open(dir: PathBuf, app: Arc<dyn App>, lock: std::fs::File) -> Result<AppState, String> {
    let opened = Arc::new(OnceLock::new());
    let mut st = open_data(dir, app::ui_notifier(app.clone(), opened.clone()), true, Some(lock))?;
    let _ = opened.set(app::Opened { inbox: st.inbox.clone(), remote: st.remote.clone(), db: st.db.clone() });
    st.desktop = app::desktop(&app);
    Ok(st)
}

/// `open_state`, with or without the default agents on a first start, with the data folder's lock when the caller holds
/// it already (`run`'s setup, which starts Hersir's log once it holds the lock: GA-281), else taking it. The log says
/// once how long each part took (GA-191), so a slow start says where its time went.
pub(crate) fn open_data(dir: PathBuf, notify: Arc<dyn Fn(runs::Note) + Send + Sync>, default_agents: bool, lock: Option<std::fs::File>)
    -> Result<AppState, String> {
    let mut timed = Timed::start();
    let lock = match lock {
        Some(lock) => lock,
        None => take_data_dir(&dir)?,
    };
    timed.part("the lock");
    // GA-218: a restore that is ready (`restore`) is swapped in first, keeping this computer's device and settings; with
    // none staged this is `Db::open`. Its result waits for the window as `restore_result`.
    let (db, restored) = gizai_core::restore::open(&dir).map_err(|e| e.to_string())?;
    if let Some(r) = &restored {
        eprintln!("hersir: {}", r.message);
        // GA-359: restored from the first screen (Restore from Hersir Cloud), the data has its own team, so the first
        // start's onboarding, which this computer's settings kept waiting, no longer waits.
        if r.ok
            && let Err(e) = gizai_core::onboarding::skip(&db)
        {
            eprintln!("hersir: skipping the onboarding after the restore failed: {e}");
        }
    }
    timed.part("the database");
    let seed = if default_agents {
        gizai_core::seed::ensure_seed_with_agents(&db, &display_name(), clis::codex_at_first_start)
    } else {
        gizai_core::seed::ensure_seed(&db, &display_name())
    }.map_err(|e| e.to_string())?;
    // A script on a new, empty data folder (HERSIR_SKIP_ONBOARDING=1) starts as if the onboarding was skipped.
    onboarding::skip_at_start(&db);
    // A test Hersir on real repositories (HERSIR_PAUSE_AGENTS=1, scripts/try-setup.sh) starts with its agents paused.
    runs::pause_at_start(&db);
    // GA-255, once: a lead agent still named as a new install named it before is named Chief now.
    match gizai_core::seed::old_lead_to_chief(&db, &seed.you_id) {
        Ok(0) => {}
        Ok(n) => eprintln!("hersir: named {n} lead agents Chief (they had the old default name)"),
        Err(e) => eprintln!("hersir: naming the lead agent Chief failed: {e}"),
    }
    // Memory (GA-258), once: the Chief's notes move from Team Lead/ to Chief/ and the links to them follow, after a backup
    // of the database (backups/gizai-before-chief-folder-<time>.db). When it fails, nothing moves: the next start tries again.
    match gizai_core::memory::lead_folder_to_chief(&db, &seed.you_id, || backup_data_dir(&dir, "before-chief-folder").map(|_| ())) {
        Ok(Some(m)) if m.moved + m.relinked + m.instructions > 0 => {
            eprintln!("hersir: moved {} of the Chief's notes from Team Lead/ to Chief/ ({} with a new name, as Chief/ had their name already); \
                       rewrote the links in {} notes and docs, and Team Lead/ in {} agents' instructions", m.moved, m.renamed.len(), m.relinked, m.instructions);
        }
        Ok(_) => {}
        Err(e) => eprintln!("hersir: moving the Chief's notes from Team Lead/ to Chief/ failed, so they stay where they are: {e}"),
    }
    // Memory (GA-96): a group of agents sharing one folder whose owner was removed goes on with its next agent.
    if let Err(e) = gizai_core::memory::ensure_groups(&db, &seed.you_id) {
        eprintln!("hersir: handing shared memory folders on failed: {e}");
    }
    // Memory (GA-172): once, the learned lines in the agents' Notes move to their notes per project, Agents/<name>/<KEY>.
    match gizai_core::memory::learned_to_projects(&db, &seed.you_id) {
        Ok(0) => {}
        Ok(n) => eprintln!("hersir: moved {n} learned lines from the agents' Notes to their notes per project"),
        Err(e) => eprintln!("hersir: moving the agents' learned lines to their notes per project failed: {e}"),
    }
    // Memory (GA-19): agents made before it get their own folder, Agents/<name>/, with a Notes note.
    if let Err(e) = gizai_core::memory::ensure_agent_folders(&db) {
        eprintln!("hersir: making the agents' memory folders failed: {e}");
    }
    timed.part("the seed");
    // GA-211: first, whatever a previous Gizai (one that crashed, or was killed) left running in this data folder's slice
    // for agent runs ends: its runs' CLIs and what they started, a browser started detached too. Linux with the slice; a
    // Gizai with another data folder has another slice, which this never touches.
    run_memory::end_leftovers_at_start(&dir);
    // Runs a previous Gizai left running: end their claude process groups (only when /proc proves they are
    // ours), save where a card's run ended (a chat answer has no worktree of its own), then mark them interrupted
    // and release their cards. GA-322: first, Hersir's git in each project's card worktrees gets its git folders from
    // the project's repository, never from files in the worktree (`worktree::card_folder`).
    card_folders(&db, &dir);
    for r in gizai_core::runs::active(&db).unwrap_or_default() {
        if let (Some(pid), Some(wt)) = (r.pid, r.worktree_path.as_deref()) {
            gizai_agents::process::end_orphan_group(pid as u32, std::path::Path::new(wt));
        }
        // and its preview (GA-182), which works in the same worktree, or a folder inside it (`cd web && …`), in a
        // process group of its own
        if let (Some(wt), Ok(Some(note))) = (r.worktree_path.as_deref(), gizai_core::screenshots::run_note(&db, &r.id))
            && let Some(pid) = note.preview_pid
        {
            gizai_agents::process::end_orphan_group_within(pid, std::path::Path::new(wt));
        }
        if let (Some(_), Some(wt)) = (&r.task_id, r.worktree_path.as_deref()) {
            runs::record_head(&db, &r.id, std::path::Path::new(wt));
        }
    }
    let _ = gizai_core::runs::recover_interrupted(&db);
    // Questions that waited for the Chief (GA-70): its run on them is gone, so they go to you.
    if let Err(e) = gizai_core::questions::recover(&db) {
        eprintln!("hersir: sending the questions that waited for the Chief to the Inbox failed: {e}");
    }
    // Messages queued in a chat wait for Send now: the answer they waited for is gone.
    let _ = gizai_core::chat::hold_all_queues(&db);
    chat::remove_stray_configs(&dir);
    // Images pasted into a chat a day ago or more (GA-304): sending copied them into the file store, and a message not
    // sent then is gone with the Hersir that wrote it.
    let pasted = pasted::clear_old(&dir, gizai_core::ids::now_ms());
    if pasted > 0 {
        eprintln!("hersir: removed {pasted} images pasted into a chat a day ago or more");
    }
    timed.part("the recovery");
    housekeeping(&db, &dir);
    timed.part("the housekeeping");
    let mcp_socket = mcp::socket_path(&dir);
    let keychain = gizai_agents::secrets::from_env();
    // GA-404: the terminal key, under its own service (Hersir), or in the same file as every secret in a test run
    let terminal_keychain: Arc<dyn gizai_agents::secrets::Keychain> = match gizai_agents::secrets::fake_file() {
        Some(_) => keychain.clone(),
        None => Arc::new(gizai_agents::secrets::OsKeychain::new(gizai_mcp::paths::TERMINAL_KEY_SERVICE)),
    };
    let tokens = Arc::new(gizai_agents::oauth::TokenStore::new(keychain.clone()));
    let libreoffice = Arc::new(gizai_agents::libreoffice::LibreOffice::new(dir.join("libreoffice")));
    // GA-373: what this computer tells its window also goes to the devices that watch it, as they asked (`remote::events`)
    let remote = Arc::new(remote::Remote::default());
    let notify = remote::events::tap(remote.clone(), notify);
    let st = AppState { keychain, tokens, db: Arc::new(db), you_id: seed.you_id, data_dir: dir, runs: Arc::new(runs::RunManager::default()),
                  run_memory: Arc::new(Default::default()), temp_base: gizai_agents::worktree::temp_base(), mcp_socket,
                  mcp_shim: mcp::shim_bin(), claude_desktop_dir: gizai_agents::claude_desktop::folder(), chat: Arc::new(chat::ChatManager::default()), code: Arc::new(code::Copies::default()), pulls: Arc::new(pulls::PullChecks::default()),
                  changes: Arc::new(changes::PullDiffs::default()), editor: Arc::new(editor::Fetches::default()),
                  github: Arc::new(github::Logins::default()), updates: Arc::new(update::Updates::default()), _lock: Arc::new(lock), notify,
                  desktop: notifications::Desktop::silent(), inbox: Arc::new(notifications::Watch::default()),
                  terminals: Arc::new(gizai_agents::terminal::Terminals::default()), streams: Arc::new(stream::Streams::default()),
                  backups: Arc::new(backups::Backups::default()), restores: Arc::new(restore::Restores::default()),
                  cloud: Arc::new(cloud::Cloud::default()), remote, libreoffice, terminal_keychain,
                  clients: Arc::new(client::Clients::default()), chief: Arc::new(chief_terminal::ChiefTerminal::default()) };
    // GA-102: the Chief's calls that wait for your approval stay waiting; one approved while Gizai closed counts as
    // failed, so it never runs twice, and its chat says so.
    pending::at_start(&st);
    timed.part("the calls that wait for approval");
    eprintln!("hersir: {}", timed.said());
    Ok(st)
}

/// The parts of the start and how long each took (GA-191, `open_data`).
struct Timed {
    at: std::time::Instant,
    began: std::time::Instant,
    parts: Vec<(&'static str, std::time::Duration)>,
}

impl Timed {
    fn start() -> Timed {
        let now = std::time::Instant::now();
        Timed { at: now, began: now, parts: vec![] }
    }

    /// The part `what` ended now.
    fn part(&mut self, what: &'static str) {
        let now = std::time::Instant::now();
        self.parts.push((what, now - self.at));
        self.at = now;
    }

    /// "the start took 182 ms: the lock 0 ms, the database 41 ms, …".
    fn said(&self) -> String {
        let ms = |d: std::time::Duration| d.as_millis();
        let parts: Vec<String> = self.parts.iter().map(|(what, d)| format!("{what} {} ms", ms(*d))).collect();
        format!("the start took {} ms: {}", ms(self.at - self.began), parts.join(", "))
    }
}
