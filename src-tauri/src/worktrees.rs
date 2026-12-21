//! Card worktrees. Settings → Data lists every card's worktree with its disk use and uncommitted files, and removes the
//! ones you choose in the background, with progress (`start_removal`, HT-116). Hersir removes a worktree by itself when its
//! card is done with it (`sweep`, HT-116): in Deploy, Done or Cancelled, archived, or idle past Settings → Data's days; and
//! when its pull request is closed without a merge (`after_close`). Every way keeps the same ones (`keep_reason`): one an
//! agent works in, one with uncommitted work, one whose branch has commits that are on neither main nor a remote. HT-168:
//! uncommitted work is what `worktree::work_files` says: Hersir's scratch (`worktree::SCRATCH`) and a change of a file's
//! mode alone don't count, and go with the worktree. Remove anyway, for one with uncommitted work, is only for one whose
//! commits are all on a remote. A new
//! card of the same project takes a finished card's worktree over, so its build stays warm (`take_over`), and at the
//! project's cap the oldest finished one that may go makes room (`make_room`). The removal itself is the one after a
//! merged pull request: `worktree::remove_card_worktree_within`. Before every removal the project's copied paths (a .env)
//! that the worktree changed are saved in Hersir's data folder (`save_leftovers`, HT-162), and Settings → Data's removal
//! can be stopped between worktrees (`cancel_removal`, HT-162).
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gizai_agents::worktree::{self, UncommittedFile};
use gizai_core::model::{Project, Task};
use gizai_core::worktrees::{self as core_worktrees, BranchCard, FinishedCard};
use serde::Serialize;

use crate::AppState;
use crate::runs::Note;

/// Above this disk use a taken-over worktree's build folder (target/) is emptied, and the card starts with a cold build
/// (`take_over_plan`): 20 GB.
pub const BUILD_LIMIT: u64 = 20 * 1024 * 1024 * 1024;

/// How many of a worktree's uncommitted files Settings → Data lists (`OldWorktree::changes`); it says how many more.
pub const SHOWN_CHANGES: usize = 10;

/// A finished card's worktree, as Settings → Data shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OldWorktree {
    pub task_id: String,
    pub identifier: String,
    pub title: String,
    /// done or cancelled
    pub category: String,
    pub project_name: String,
    pub branch: String,
    pub path: String,
    /// The disk space its files take, in bytes, as du counts it.
    pub bytes: u64,
    /// The files whose uncommitted changes keep it (`worktree::work_files`), untracked ones included. HT-168: Hersir's
    /// scratch and a change of a file's mode alone don't count.
    pub uncommitted: usize,
    /// The first of those files (at most `SHOWN_CHANGES`), in git status's order: each one's path and whether it is new,
    /// changed or deleted.
    pub changes: Vec<UncommittedFile>,
    /// An agent is working in it right now.
    pub live: bool,
    /// HT-116: its column's name ("Done", "Work").
    pub column: String,
    /// HT-116: its project's key, for the sums per project.
    pub project_key: String,
    /// HT-116: the card is done with it (Deploy, Done, Cancelled or archived): Hersir removes it by itself.
    pub finished: bool,
    /// HT-116: how many commits its branch has that are on neither main nor a remote-tracking branch, as this computer
    /// knows without asking a remote: such a worktree stays when Hersir removes worktrees by itself. HT-168: for one with
    /// uncommitted work that no agent works in, as the keep rules count them (`unpushed`: the project's repository is
    /// asked when this computer doesn't know), since Remove anyway is offered only at 0.
    pub unpushed: u32,
}

/// What removing one card's worktree did.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemovedWorktree {
    pub task_id: String,
    pub identifier: String,
    pub removed: bool,
    /// What happened ("removed its worktree and deleted branch gizai/gz-1-x"), or why it stayed.
    pub note: String,
    /// HT-116: the disk space its removal gave back, in bytes (its last counted disk use); 0 when it stayed.
    #[serde(default)]
    pub bytes: u64,
}

/// HT-116: how long git may take to remove one worktree before Hersir stops it and goes on with the next (`too_long`).
pub const REMOVE_LIMIT: Duration = Duration::from_secs(5 * 60);

/// HT-116: how often Hersir looks for worktrees its cards are done with (`sweep`), and how long after it starts.
pub const SWEEP_EVERY: Duration = Duration::from_secs(2 * 60);
pub const FIRST_SWEEP_AFTER: Duration = Duration::from_secs(60);

/// HT-116: how many worktrees one pass of `sweep` removes at most; the rest go in the next passes.
pub const SWEEP_AT_MOST: usize = 5;

/// What a taken-over worktree keeps of the finished card (all other untracked and ignored files go): the project's
/// copied paths, and the dependency and build folders Gizai knows (vendor/, node_modules/, target/).
pub fn keep_on_reuse(project: &Project) -> Vec<String> {
    let mut keep = project.worktree_copy.clone();
    for k in ["vendor/", "node_modules/", "target/"] {
        if !keep.iter().any(|p| p.trim_end_matches('/') == k.trim_end_matches('/')) {
            keep.push(k.to_string());
        }
    }
    keep
}

/// What a card keeps when it takes over a finished card's worktree (`take_over_plan`).
#[derive(Debug, Clone, PartialEq)]
pub struct TakeOver {
    /// The paths it keeps, relative to the worktree (`keep_on_reuse`, without target/ when that is emptied).
    pub keep: Vec<String>,
    /// The disk use of the build folder (target/) it empties, in bytes: set when that is over the limit.
    pub emptied: Option<u64>,
}

/// What a card keeps when it takes over the finished card's worktree at `from`: `keep_on_reuse`'s paths, its build
/// folder target/ only while that takes at most `limit` bytes (`BUILD_LIMIT`; tests give a small one). A build folder
/// grows card after card, so above the limit target/ goes with the rest (`worktree::reuse`'s `git clean -dx`) and the
/// card starts with a cold build. A target/ that is a link stays: emptying it would free nothing here.
pub fn take_over_plan(project: &Project, from: &Path, limit: u64) -> TakeOver {
    let keep = keep_on_reuse(project);
    let target = from.join("target");
    let bytes = if std::fs::symlink_metadata(&target).is_ok_and(|m| m.is_dir()) { disk_use(&target) } else { 0 };
    if bytes <= limit {
        return TakeOver { keep, emptied: None };
    }
    // as `worktree::reuse` reads the paths: "target", "./target" and "/target/" are all the build folder, and a folder in
    // it (a copied "target/debug") would keep most of it
    let keep = keep.into_iter().filter(|k| {
        let k = k.trim().trim_start_matches("./").trim_matches('/');
        k != "target" && !k.starts_with("target/")
    }).collect();
    TakeOver { keep, emptied: Some(bytes) }
}

/// A card without a worktree (`task`) takes over the worktree of a finished card of its project, so its build stays
/// warm: the first of `reusable`'s that `worktree::reuse_on` can move to `base_dir` (the project's part of Gizai's
/// worktree folder) and switch to the card's branch (`worktree::card_branch`), made from `start` when it has none yet.
/// A build folder over `limit` (`BUILD_LIMIT`) is emptied (`take_over_plan`), and the card's activity says so. None
/// when there is none to take over. Measuring the build folder walks it, so call it off the async threads.
pub fn take_over(st: &AppState, project: &Project, task: &Task, repo: &Path, base_dir: &Path, start: &str, limit: u64)
    -> Option<worktree::Worktree> {
    let branch = worktree::card_branch(task.branch.as_deref(), &task.identifier, &task.title);
    for (card, from) in reusable(st, &project.id, base_dir) {
        let plan = take_over_plan(project, &from, limit);
        match worktree::reuse_on(repo, &from, base_dir, &task.identifier, &branch, start, &plan.keep) {
            Ok(wt) => {
                // GA-210: the finished card's runs' temp folder is named after its old place; the new card gets its own
                if let Err(e) = worktree::remove_run_temp(&st.temp_base, &from) {
                    eprintln!("hersir: couldn't remove the temp folder of {}'s worktree: {e}", card.identifier);
                }
                if let Some(bytes) = plan.emptied {
                    let said = format!("took over {}'s worktree and emptied its build folder (target/, {}): it was over {}",
                                       card.identifier, size(bytes), size(limit));
                    let _ = gizai_core::pulls::note_cleanup(&st.db, &task.id, &said);
                    (st.notify)(Note::RowsChanged("tasks"));
                }
                return Some(wt);
            }
            Err(e) => eprintln!("hersir: {} couldn't take over the worktree {}: {e}", task.identifier, from.display()),
        }
    }
    None
}

/// HT-116: what a card without a worktree (`task`) gets before Hersir makes it a new one: a finished card's worktree to
/// take over (`take_over`); else, with the project at its cap (Settings → Data, `core_worktrees::CAP`) of worktrees in
/// its part of Hersir's worktree folder (`base_dir`), the oldest finished card's worktree that the keep rules let go
/// (`keep_reason`) is removed to make room, and that card's activity says so. None: the card gets a new worktree, also
/// when none could go (Settings → Data then says the project is over its cap). Off the async threads.
pub fn make_room(st: &AppState, project: &Project, task: &Task, repo: &Path, base_dir: &Path, start: &str) -> Option<worktree::Worktree> {
    if let Some(wt) = take_over(st, project, task, repo, base_dir, start, BUILD_LIMIT) {
        return Some(wt);
    }
    let cap = core_worktrees::limits(&st.db).cap as usize;
    let count = worktree::checked_out(repo).map(|m| m.values().filter(|p| worktree::is_inside(p, base_dir)).count()).unwrap_or(0);
    if count < cap {
        return None;
    }
    let cards = core_worktrees::cards(&st.db, Some(&project.id)).unwrap_or_default().into_iter()
        .filter(|c| c.task_id != task.id && core_worktrees::is_finished(&c.category, c.archived)).collect();
    let mut found: Vec<(BranchCard, PathBuf)> = with_worktree(st, cards).into_iter().filter(|(_, wt)| worktree::is_inside(wt, base_dir)).collect();
    // the oldest finished first
    found.sort_by_key(|(c, _)| c.finished_at);
    // not while another pass removes (it may take minutes): the card starts over the cap, and Settings → Data says so
    let pass = pass_lock(st);
    let Ok(_held) = pass.try_lock() else { return None };
    for (c, wt) in found {
        if keep_reason(st, &c, &wt).is_some() {
            continue;
        }
        let why = format!("to make room for {}: {} had {count} worktrees, its cap is {cap}", task.identifier, project.name);
        let r = remove_card(st, &c, &wt, How { stash: false, delete_merged: true, context: why, once: false });
        if r.removed {
            (st.notify)(Note::RowsChanged("tasks"));
            return None;
        }
    }
    None
}

/// The cards whose branch is checked out in a worktree inside Gizai's worktree folder, with that worktree. From now on
/// Hersir's git in each project's part of that folder gets its git folders from the project's repository
/// (`worktree::card_folder`), also before a run made one there since Hersir started.
fn with_worktree(st: &AppState, cards: Vec<BranchCard>) -> Vec<(BranchCard, PathBuf)> {
    let dir = st.data_dir.join("worktrees");
    let mut by_repo: HashMap<String, HashMap<String, PathBuf>> = HashMap::new();
    cards.into_iter().filter_map(|c| {
        let branches = by_repo.entry(c.repo_path.clone()).or_insert_with(|| {
            worktree::card_folder(&dir.join(&c.project_key), Path::new(&c.repo_path));
            worktree::checked_out(Path::new(&c.repo_path)).unwrap_or_default()
        });
        let wt = branches.get(&c.branch)?.clone();
        (wt.is_dir() && worktree::is_inside(&wt, &dir)).then_some((c, wt))
    }).collect()
}

/// The cards an agent works on now, their run's worktree being made included.
fn live_cards(st: &AppState) -> HashSet<String> {
    crate::runs::live(st).into_iter().map(|r| r.task_id).chain(crate::runs::starting(st)).collect()
}

/// The worktrees a new card of `project_id` can take over, with their cards, the most recently finished card's first: a
/// Done or Cancelled card's, in the project's part of Gizai's worktree folder (`base_dir`), with no agent working in it
/// and no uncommitted work (`worktree::work_files`; HT-168: its scratch and mode changes are undone when it is taken
/// over). A card that isn't finished never gives its worktree.
fn reusable(st: &AppState, project_id: &str, base_dir: &Path) -> Vec<(FinishedCard, PathBuf)> {
    let Ok(cards) = core_worktrees::finished(&st.db, Some(project_id)) else { return vec![] };
    let live = live_cards(st);
    with_worktree(st, cards).into_iter()
        .filter(|(c, wt)| !live.contains(&c.task_id) && worktree::is_inside(wt, base_dir) && worktree::work_files(wt).is_ok_and(|f| f.is_empty())
            && unpushed(st, c) == 0)
        .collect()
}

/// Settings → Data (HT-116): every card's worktree, in any column, with its disk use, the uncommitted files that keep it
/// (HT-168: `worktree::work_files`) and the commits only this computer has, by project, the most recently finished
/// (else changed) first in each. Counting walks every folder, so call it off the async threads; Remove's progress uses
/// what it counted (`freed`).
pub fn list(st: &AppState) -> Result<Vec<OldWorktree>, String> {
    let cards = core_worktrees::cards(&st.db, None).map_err(|e| e.to_string())?;
    let live = live_cards(st);
    let mut out: Vec<OldWorktree> = with_worktree(st, cards).into_iter().map(|(c, wt)| {
        let files = worktree::work_files(&wt).unwrap_or_default();
        let bytes = disk_use(&wt);
        SIZES.lock().unwrap_or_else(|e| e.into_inner()).insert(wt.clone(), bytes);
        let live = live.contains(&c.task_id);
        // HT-168: Remove anyway is offered only when every commit is on a remote, as its removal counts them
        let unpushed = match local_unpushed(&c) {
            1.. if !files.is_empty() && !live => unpushed(st, &c),
            n => n,
        };
        OldWorktree {
            bytes, uncommitted: files.len(), changes: files.into_iter().take(SHOWN_CHANGES).collect(),
            live, path: wt.display().to_string(), finished: core_worktrees::is_finished(&c.category, c.archived),
            unpushed, column: if c.archived { "Archived".into() } else { c.column.clone() },
            project_key: c.project_key, task_id: c.task_id, identifier: c.identifier, title: c.title, category: c.category,
            project_name: c.project_name, branch: c.branch,
        }
    }).collect();
    // by project, in the order the first of each came
    let order: Vec<String> = out.iter().fold(vec![], |mut o, w| { if !o.contains(&w.project_key) { o.push(w.project_key.clone()); } o });
    out.sort_by_key(|w| order.iter().position(|k| *k == w.project_key));
    Ok(out)
}

/// HT-166: whether Settings → Data shows "Install sccache to share Rust builds between cards.": a project that isn't
/// archived has a linked folder with a Cargo.toml at its top, and sccache is not on the PATH the runs use
/// (`runs::command_path`), so Rust cards can't share their builds (`prepare::shared_rust_cache`).
pub fn sccache_hint(st: &AppState) -> Result<bool, String> {
    let projects = gizai_core::projects::list(&st.db).map_err(|e| e.to_string())?;
    let folders: Vec<PathBuf> = projects.into_iter()
        .filter(|p| p.status != "archived")
        .filter_map(|p| p.repo_path.filter(|r| !r.trim().is_empty()).map(PathBuf::from))
        .collect();
    if folders.is_empty() {
        return Ok(false);
    }
    Ok(gizai_agents::prepare::sccache_hint(&folders, &crate::runs::command_path()))
}

/// Removes the worktrees of these cards now (the call waits for them all; Settings → Data starts `start_removal` instead,
/// which goes in the background), never by force: one with uncommitted work stays (`worktree::work_files`; Hersir's
/// scratch and mode changes go with it), and so do one an agent is working in and one whose branch has commits that are
/// on neither main nor a remote (`keep_reason`). A card's branch is
/// deleted only when the project's main branch has all its commits. Each card's activity says what happened.
pub fn remove(st: &AppState, task_ids: &[String]) -> Result<Vec<RemovedWorktree>, String> {
    remove_cards(st, task_ids, false)
}

/// Remove anyway (Settings → Data, after you confirmed), for a card's worktree with uncommitted work: Hersir's scratch is
/// deleted (`worktree::clear_scratch`), then the changes go into git's stash, as "<identifier> leftover, removed in
/// Settings" (`worktree::stash_all`), so nothing is lost. Then the worktree is removed as `remove` does it, its branch
/// only when main has all its commits. When the stash fails, nothing is removed and the note says why. One an agent is
/// working in stays. HT-168: so does one whose branch has commits that are on neither main nor a remote (`unpushed`),
/// before anything is stashed: there is no override for those.
pub fn remove_anyway(st: &AppState, task_id: &str) -> Result<RemovedWorktree, String> {
    let mut out = remove_cards(st, &[task_id.to_string()], true)?;
    out.pop().ok_or_else(|| format!("{task_id} has no worktree"))
}

/// `remove`, with `stash`: Remove anyway's stash of uncommitted changes first.
fn remove_cards(st: &AppState, task_ids: &[String], stash: bool) -> Result<Vec<RemovedWorktree>, String> {
    let pass = pass_lock(st);
    let _held = pass.lock().unwrap_or_else(|e| e.into_inner());
    let found = found_for(st, task_ids)?;
    let out = task_ids.iter().map(|id| remove_found(st, &found, id, stash)).collect();
    (st.notify)(Note::RowsChanged("tasks"));
    Ok(out)
}

/// The cards of `task_ids` that have a worktree in Hersir's folder, with it.
fn found_for(st: &AppState, task_ids: &[String]) -> Result<Vec<(BranchCard, PathBuf)>, String> {
    let wanted: HashSet<&str> = task_ids.iter().map(String::as_str).collect();
    let cards: Vec<BranchCard> = core_worktrees::cards(&st.db, None).map_err(|e| e.to_string())?
        .into_iter().filter(|c| wanted.contains(c.task_id.as_str())).collect();
    Ok(with_worktree(st, cards))
}

/// Settings → Data's removal of card `id`'s worktree (in `found`), with Remove anyway's `stash`.
fn remove_found(st: &AppState, found: &[(BranchCard, PathBuf)], id: &str, stash: bool) -> RemovedWorktree {
    match found.iter().find(|(c, _)| c.task_id == id) {
        Some((c, wt)) => {
            let how = How { stash, delete_merged: true, context: "in Settings → Data".into(), once: false };
            remove_card(st, c, wt, how)
        }
        None => {
            let identifier = gizai_core::tasks::get(&st.db, id).map(|t| t.identifier).unwrap_or_else(|_| id.to_string());
            RemovedWorktree { task_id: id.to_string(), identifier, removed: false, note: "has no worktree".into(), bytes: 0 }
        }
    }
}

/// How one removal goes (`remove_card`).
struct How {
    /// Remove anyway: uncommitted changes go into git's stash first. HT-168: a worktree whose branch has commits only this
    /// computer has stays, every way, Remove anyway included.
    stash: bool,
    /// Delete the branch when main has all its commits (all but after a closed pull request, whose branch stays).
    delete_merged: bool,
    /// After what was done, in the card's activity: "in Settings → Data", "after it went to Done".
    context: String,
    /// A worktree that stays says why in the activity once, not at every pass (Hersir's own passes).
    once: bool,
}

/// HT-116: why Hersir keeps the card's worktree `wt` when it would remove it by itself, in words for after "kept its
/// worktree: ", or None when the keep rules let it go. The same for every way of removing: an agent works in it (its run's
/// worktree being made included), it has uncommitted work (`worktree::work_files`: untracked files included; ignored
/// ones, such as `.env` and build folders, don't count, and HT-168: nor do Hersir's scratch and a change of a file's mode
/// alone), or its branch has commits that are on neither main nor a remote (`unpushed`). The
/// removal itself keeps more (`worktree::remove_card_worktree_within`): one that isn't Hersir's, whose git folder a run
/// changed, with a nested repository, or that git refuses.
pub fn keep_reason(st: &AppState, card: &BranchCard, wt: &Path) -> Option<String> {
    if crate::runs::working_on(st, &card.task_id) {
        return Some("an agent is working in it".into());
    }
    if worktree::work_files(wt).is_ok_and(|f| !f.is_empty()) {
        return Some("it has uncommitted changes".into());
    }
    match unpushed(st, card) {
        0 => None,
        n => Some(unpushed_words(card, n)),
    }
}

/// "branch hersir/ht-1-x has 2 commits that are on neither main nor a remote".
fn unpushed_words(c: &BranchCard, n: u32) -> String {
    format!("branch {} has {} that {} on neither {} nor a remote", c.branch, count(n as usize, "commit"), if n == 1 { "is" } else { "are" },
            c.default_branch)
}

/// One card's removal, the way `how` says, and what it did; the card's activity says it (`how.once`: a worktree that
/// stays says why once). One an agent is working in stays, without a line.
fn remove_card(st: &AppState, c: &BranchCard, wt: &Path, how: How) -> RemovedWorktree {
    let kept = |note: String| {
        if !how.once {
            let _ = gizai_core::pulls::note_cleanup(&st.db, &c.task_id, &format!("{note} {}", how.context));
        } else {
            note_once(st, &c.task_id, &note);
        }
        RemovedWorktree { task_id: c.task_id.clone(), identifier: c.identifier.clone(), removed: false, note, bytes: 0 }
    };
    if crate::runs::working_on(st, &c.task_id) {
        return RemovedWorktree { task_id: c.task_id.clone(), identifier: c.identifier.clone(), removed: false,
                                 note: "kept its worktree: an agent is working in it".into(), bytes: 0 };
    }
    let mut said = vec![];
    let mut saved = None;
    // HT-168: what keeps it; Hersir's scratch and changes of a file's mode alone go with it (`worktree::tidy`)
    let changes = worktree::work_files(wt).map(|f| f.len()).unwrap_or(0);
    if changes > 0 && how.stash {
        // HT-168: commits only this computer has keep it, with no override: said before anything goes into the stash
        if let n @ 1.. = unpushed(st, c) {
            return kept(format!("kept its worktree: {}", unpushed_words(c, n)));
        }
        // HT-162: before the stash, so a copied path that can't be saved keeps the worktree as it was
        saved = match save_leftovers(st, c, wt) {
            Ok(s) => Some(s),
            Err(why) => return kept(format!("kept its worktree: {why}")),
        };
        // HT-168: the scratch is deleted, not stashed: the stash holds the files Settings → Data named
        let _ = worktree::clear_scratch(wt);
        let message = stash_message(&c.identifier);
        if let Err(e) = worktree::stash_all(wt, &message) {
            let why = match e { gizai_agents::AgentError::Git(m) => m, other => other.to_string() };
            return kept(format!("kept its worktree: git couldn't put its uncommitted {} in the stash, so nothing was removed ({})",
                                plural(changes, "change"), why.trim_end_matches('.')));
        }
        said.push(format!("put its {changes} uncommitted {} in git's stash as \"{message}\"", plural(changes, "change")));
    } else if changes > 0 && how.once {
        return kept("kept its worktree: it has uncommitted changes".into());
    }
    if let n @ 1.. = unpushed(st, c) {
        return kept(format!("kept its worktree: {}", unpushed_words(c, n)));
    }
    // HT-162: a copied path (.env) the worktree changed is saved before git deletes it; one that can't be saved keeps it
    let saved = match saved {
        Some(s) => s,
        None => match save_leftovers(st, c, wt) {
            Ok(s) => s,
            Err(why) => return kept(format!("kept its worktree: {why}")),
        },
    };
    let repo = Path::new(&c.repo_path);
    let merged = how.delete_merged && mains(c).iter().any(|m| worktree::merged(repo, &c.branch, m));
    let bytes = freed(wt);
    let removal = worktree::remove_card_worktree_within(repo, &st.data_dir.join("worktrees"), &st.temp_base, &c.branch, merged,
                                                        Some(REMOVE_LIMIT));
    saved.note(st, removal.removed.is_some());
    if removal.kept.is_some() && how.once && said.is_empty() {
        return kept(sentence(&removal.phrases(&c.branch)));
    }
    said.extend(removal.phrases(&c.branch));
    if !merged && removal.kept.is_none() && how.delete_merged {
        said.push(format!("kept branch {}, which has commits {} doesn't", c.branch, c.default_branch));
    }
    let note = sentence(&said);
    let _ = gizai_core::pulls::note_cleanup(&st.db, &c.task_id, &format!("{note} {}", how.context));
    let removed = removal.removed.is_some();
    if removed {
        SIZES.lock().unwrap_or_else(|e| e.into_inner()).remove(wt);
    }
    RemovedWorktree { task_id: c.task_id.clone(), identifier: c.identifier.clone(), removed, note, bytes: if removed { bytes } else { 0 } }
}

/// Writes `note` in the card's activity unless it said so already since its worktree was last removed.
fn note_once(st: &AppState, task_id: &str, note: &str) {
    let lines = core_worktrees::cleanups(&st.db, task_id, 50).unwrap_or_default();
    let said = lines.iter().take_while(|l| !l.starts_with("removed its worktree")).any(|l| l == note);
    if !said {
        let _ = gizai_core::pulls::note_cleanup(&st.db, task_id, note);
        (st.notify)(Note::RowsChanged("tasks"));
    }
}

/// The project's main branch here and as last fetched (a run fetches it into one of these).
fn mains(c: &BranchCard) -> [String; 3] {
    [c.default_branch.clone(), format!("refs/gizai/base/{}", c.default_branch), format!("refs/remotes/origin/{}", c.default_branch)]
}

/// HT-116: why the worktree of card `task_id` stays after a merge (`pulls::clean_up`): its branch has commits that are on
/// neither main nor a remote (`unpushed`). None when it has none, or no worktree in Hersir's folder.
pub fn unpushed_reason(st: &AppState, task_id: &str) -> Option<String> {
    let found = found_for(st, &[task_id.to_string()]).ok()?;
    let (c, _) = found.first()?;
    match unpushed(st, c) {
        0 => None,
        n => Some(unpushed_words(c, n)),
    }
}

/// The commits of the card's branch that are on neither main nor a remote-tracking branch (`worktree::unpushed_anywhere`);
/// 0 when the branch is gone.
fn local_unpushed(c: &BranchCard) -> u32 {
    worktree::unpushed_anywhere(Path::new(&c.repo_path), &c.branch, &mains(c)).unwrap_or(0)
}

/// `local_unpushed`, and when there are such commits, the project's repository asked for its copy of the branch
/// (`git ls-remote`, the way Hersir's push goes, at most `ASK_LIMIT`): a push to a link rather than a remote's name moves
/// no remote-tracking branch. 0 when that copy has the branch's latest commit.
fn unpushed(st: &AppState, c: &BranchCard) -> u32 {
    let n = local_unpushed(c);
    if n == 0 || remote_has_tip(st, c) == Some(true) {
        return 0;
    }
    n
}

/// How long `unpushed` waits for the repository's answer.
const ASK_LIMIT: Duration = Duration::from_secs(30);

/// How long the repository's answer for a branch at one commit counts (`remote_has_tip`): Hersir's own pass every two
/// minutes doesn't ask it again each time for a worktree it keeps.
const ANSWER_KEEPS: Duration = Duration::from_secs(60 * 60);

/// The repository's last answers: (repository, branch) → (the branch's latest commit here, when, whether it had it).
static ANSWERS: Mutex<BTreeMap<(String, String), (String, std::time::Instant, bool)>> = Mutex::new(BTreeMap::new());

/// Whether the project's repository has the card's branch at (or past) its latest commit here; None when it can't tell.
/// An answer for the same commit counts for `ANSWER_KEEPS`.
fn remote_has_tip(st: &AppState, c: &BranchCard) -> Option<bool> {
    let repo = Path::new(&c.repo_path);
    let tip = worktree::rev_parse(repo, &format!("refs/heads/{}", c.branch)).ok()?;
    let key = (c.repo_path.clone(), c.branch.clone());
    if let Some((at_tip, when, had)) = ANSWERS.lock().unwrap_or_else(|e| e.into_inner()).get(&key)
        && *at_tip == tip && when.elapsed() < ANSWER_KEEPS {
        return Some(*had);
    }
    let had = ask_remote(st, c)?;
    ANSWERS.lock().unwrap_or_else(|e| e.into_inner()).insert(key, (tip, std::time::Instant::now(), had));
    Some(had)
}

/// `remote_has_tip`, asked now.
fn ask_remote(st: &AppState, c: &BranchCard) -> Option<bool> {
    let repo = Path::new(&c.repo_path);
    let project = gizai_core::projects::get(&st.db, &c.project_id).ok()?;
    let link = gizai_core::repo_url::normalize(project.repo_url.as_deref()?).ok().flatten()?;
    let over = crate::pulls::push_over_for(st, &link.provider).ok()?;
    let head = format!("refs/heads/{}", c.branch);
    let listed = worktree::ls_remote(repo, &crate::pulls::push_to(repo, &link.url), std::slice::from_ref(&head), &over, ASK_LIMIT).ok()?;
    let Some((_, theirs)) = listed.into_iter().find(|(r, _)| *r == head) else { return Some(false) };
    let ours = worktree::rev_parse(repo, &head).ok()?;
    Some(ours == theirs || worktree::is_ancestor(repo, &ours, &theirs) == Some(true))
}

/// The disk use `list` (or Settings → Data's removal, `count_first`) counted for the worktree `wt`; 0 when nothing did.
fn freed(wt: &Path) -> u64 {
    SIZES.lock().unwrap_or_else(|e| e.into_inner()).get(wt).copied().unwrap_or(0)
}

/// Settings → Data's removal counts the disk use of a worktree `list` didn't count, for its "freed".
fn count_first(wt: &Path) {
    if SIZES.lock().unwrap_or_else(|e| e.into_inner()).contains_key(wt) {
        return;
    }
    let bytes = disk_use(wt);
    SIZES.lock().unwrap_or_else(|e| e.into_inner()).insert(wt.to_path_buf(), bytes);
}

/// The disk use `list` last counted per worktree.
static SIZES: Mutex<BTreeMap<PathBuf, u64>> = Mutex::new(BTreeMap::new());

/// One removal pass at a time per data folder: Settings → Data's, Hersir's own (`sweep`) and the cap's (`make_room`).
static PASSES: Mutex<BTreeMap<PathBuf, Arc<Mutex<()>>>> = Mutex::new(BTreeMap::new());

fn pass_lock(st: &AppState) -> Arc<Mutex<()>> {
    PASSES.lock().unwrap_or_else(|e| e.into_inner()).entry(st.data_dir.clone()).or_default().clone()
}

// ---- HT-162: a copied path the worktree changed is saved before it goes ----

/// HT-162: the folder in Hersir's data folder `data_dir` with the copied paths that card `identifier` of project
/// `project_key` had changed in its worktree, saved before it went: `<data>/worktree-leftovers/<project key>/<identifier>`.
pub fn leftovers_dir(data_dir: &Path, project_key: &str, identifier: &str) -> PathBuf {
    // a key or identifier is one folder's name, whatever it holds
    let name = |s: &str| {
        let s: String = s.chars().map(|c| if matches!(c, '/' | '\\' | ':') || c.is_control() { '_' } else { c }).collect();
        if s.is_empty() || s == "." || s == ".." { "_".to_string() } else { s }
    };
    data_dir.join(LEFTOVERS).join(name(project_key)).join(name(identifier))
}

/// The folder of `leftovers_dir`, in Hersir's data folder.
const LEFTOVERS: &str = "worktree-leftovers";

/// HT-162: what was saved of a card's worktree before its removal (`save_leftovers`).
#[derive(Debug, Clone, Default)]
pub struct Leftovers {
    task_id: String,
    wt: PathBuf,
    /// The copied paths it saved (".env"), as the project's copy list has them.
    pub paths: Vec<String>,
    /// Where: `leftovers_dir`.
    pub dir: PathBuf,
}

impl Leftovers {
    /// "saved .env, which differed from the main checkout, in <dir>"; None when it saved nothing.
    pub fn line(&self) -> Option<String> {
        (!self.paths.is_empty()).then(|| format!("saved {}, which differed from the main checkout, in {}", sentence(&self.paths),
                                                 self.dir.display()))
    }

    /// The card's activity says what was saved (`line`), once: after its worktree was `removed`, or when it stayed but
    /// git had deleted one of the saved paths already (a removal stopped at `REMOVE_LIMIT`). A worktree that stays with
    /// them all says nothing: the next removal saves them again.
    pub fn note(&self, st: &AppState, removed: bool) {
        let Some(line) = self.line() else { return };
        if removed || self.paths.iter().any(|p| std::fs::symlink_metadata(self.wt.join(p)).is_err()) {
            let _ = gizai_core::pulls::note_cleanup(&st.db, &self.task_id, &line);
            (st.notify)(Note::RowsChanged("tasks"));
        }
    }
}

/// HT-162: before card `c`'s worktree `wt` goes, by any way (Hersir's own, Remove, Remove anyway, after a merge), saves
/// the project's copied paths (project form → New worktrees, such as .env) that differ there from the main checkout:
/// they are ignored files, which git deletes with the worktree (`prepare::save_changed_copies`: files only, never through a
/// symlink). They go in `leftovers_dir`, in place of what an earlier removal of the card saved. Err: why the worktree
/// stays, in words for after "kept its worktree: ".
fn save_leftovers(st: &AppState, c: &BranchCard, wt: &Path) -> Result<Leftovers, String> {
    let dir = leftovers_dir(&st.data_dir, &c.project_key, &c.identifier);
    let out = Leftovers { task_id: c.task_id.clone(), wt: wt.to_path_buf(), paths: vec![], dir: dir.clone() };
    let copy = gizai_core::projects::get(&st.db, &c.project_id)
        .map_err(|e| format!("Hersir couldn't read which paths its project copies from the main checkout ({e})"))?.worktree_copy;
    if copy.iter().all(|p| gizai_agents::prepare::copy_path(p).is_none()) {
        return Ok(out);
    }
    private_folder(&st.data_dir.join(LEFTOVERS));
    match gizai_agents::prepare::save_changed_copies(Path::new(&c.repo_path), wt, &copy, &dir) {
        Ok(paths) => Ok(Leftovers { paths, ..out }),
        Err((path, why)) => Err(format!("Hersir couldn't save {path}, which differs from the main checkout, in {} ({why})", dir.display())),
    }
}

/// HT-162: `save_leftovers` for a removal outside this module (`pulls::clean_up`, after a merge): card `task_id`'s
/// worktree in Hersir's folder. Ok(None): it has none. Err: why it stays, for after "kept its worktree: ".
pub fn save_before_removal(st: &AppState, task_id: &str) -> Result<Option<Leftovers>, String> {
    let found = found_for(st, &[task_id.to_string()])?;
    let Some((c, wt)) = found.first() else { return Ok(None) };
    save_leftovers(st, c, wt).map(Some)
}

/// Makes the folder `dir` if it isn't there, readable by you only (Linux and macOS): a saved .env holds secrets.
fn private_folder(dir: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        if !dir.exists() {
            let _ = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir);
        }
    }
    #[cfg(not(unix))]
    {
        let _ = std::fs::create_dir_all(dir);
    }
}

// ---- HT-116: Hersir's own clean-up ----

/// HT-116: Hersir's own pass (at start and every `SWEEP_EVERY`, at `now_ms`): the worktree of a card in Deploy, Done or
/// Cancelled, or archived, goes; so does that of a card in no work column (Backlog, To do, Review) that nothing touched
/// for Settings → Data's days (`core_worktrees::IDLE_DAYS`; 0 keeps them). A card that moved there any way (the board, a
/// tool, by hand) counts. The keep rules decide (`keep_reason`), and the card's activity says what was removed, or once
/// why it stays. Skipped while another pass runs (Settings → Data's Remove). Blocking: call it off the async threads.
pub fn sweep(st: &AppState, now_ms: i64) -> Vec<RemovedWorktree> {
    let pass = pass_lock(st);
    let Ok(_held) = pass.try_lock() else { return vec![] };
    let Ok(cards) = core_worktrees::cards(&st.db, None) else { return vec![] };
    let idle_days = core_worktrees::limits(&st.db).idle_days;
    let idle_ms = i64::from(idle_days) * 24 * 60 * 60 * 1000;
    let live = live_cards(st);
    let due: Vec<(BranchCard, String)> = cards.into_iter().filter(|c| !live.contains(&c.task_id)).filter_map(|c| {
        let why = if c.archived {
            "after it was archived".to_string()
        } else if core_worktrees::is_finished(&c.category, false) {
            format!("after it went to {}", if c.column.is_empty() { &c.category } else { &c.column })
        } else if idle_days > 0 && !core_worktrees::is_work_column(&c.category) && now_ms - c.touched_at > idle_ms {
            format!("after {idle_days} days untouched in {}", if c.column.is_empty() { &c.category } else { &c.column })
        } else {
            return None;
        };
        Some((c, why))
    }).collect();
    if due.is_empty() {
        return vec![];
    }
    let whys: HashMap<String, String> = due.iter().map(|(c, w)| (c.task_id.clone(), w.clone())).collect();
    let mut out = vec![];
    let mut tried = 0;
    for (c, wt) in with_worktree(st, due.into_iter().map(|(c, _)| c).collect()) {
        // a few at a time: each holds its repository's lock while git deletes, and cards starting there wait for it
        if tried >= SWEEP_AT_MOST {
            break;
        }
        let context = whys.get(&c.task_id).cloned().unwrap_or_default();
        let r = remove_card(st, &c, &wt, How { stash: false, delete_merged: true, context, once: true });
        if r.removed || r.note.contains("took longer than") {
            tried += 1;
        }
        out.push(r);
    }
    if out.iter().any(|r| r.removed) {
        (st.notify)(Note::RowsChanged("tasks"));
    }
    out
}

/// HT-116: the PR check saw the pull request of card `task_id` closed without a merge: its worktree goes, its branch
/// stays (the pull request can be opened again), and the card's activity says so, or once why it stays (`keep_reason`).
/// None when it has no worktree in Hersir's folder. Blocking.
pub fn after_close(st: &AppState, task_id: &str) -> Option<RemovedWorktree> {
    // without the pass lock: the PR check mustn't wait for Settings → Data's removal of many (git's own lock per repository
    // keeps two removals of one worktree apart)
    let found = found_for(st, &[task_id.to_string()]).ok()?;
    let (c, wt) = found.first()?;
    let how = How { stash: false, delete_merged: false, context: "after its pull request was closed".into(), once: true };
    let r = remove_card(st, c, wt, how);
    (st.notify)(Note::RowsChanged("tasks"));
    Some(r)
}

// ---- HT-116: Settings → Data's Remove, in the background ----

/// Settings → Data's removal as it goes: how many of how many, the space given back, the card it is at, and a result per
/// worktree in the order they were asked for. `running` false: it ended, every one it got to with its result (HT-162:
/// after Stop, `stopped`, the ones after it have none).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemovalJob {
    pub running: bool,
    pub total: usize,
    pub done: usize,
    pub removed: usize,
    /// The disk space given back so far, in bytes.
    pub freed: u64,
    /// The card whose worktree it removes now.
    pub current: Option<String>,
    pub results: Vec<RemovedWorktree>,
    /// Remove anyway: uncommitted changes went into git's stash first.
    pub anyway: bool,
    /// HT-162: Stop was pressed (`cancel_removal`). While it runs: it ends after the worktree it is on. Once it ended: it
    /// ended before the rest (`done` < `total`); Stop during the last one leaves it false.
    pub stopped: bool,
}

/// The last removal per data folder.
static JOBS: Mutex<BTreeMap<PathBuf, RemovalJob>> = Mutex::new(BTreeMap::new());

/// Sets `running` false when the job's thread ends, also when it panics: the removal never stays on "Removing…".
struct Ended(PathBuf);

impl Drop for Ended {
    fn drop(&mut self) {
        if let Some(j) = JOBS.lock().unwrap_or_else(|e| e.into_inner()).get_mut(&self.0) {
            j.running = false;
            j.current = None;
        }
    }
}

/// HT-116: starts removing the worktrees of these cards (Settings → Data, after you confirmed; `anyway`: Remove anyway) in
/// the background, one at a time, and returns at once. `removal` says how far it got. One that git takes longer than
/// `REMOVE_LIMIT` for is stopped and said so, and the rest go on. Stop (`cancel_removal`, HT-162) ends it after the one it
/// is on. Refused while one runs.
pub fn start_removal(st: &AppState, task_ids: Vec<String>, anyway: bool) -> Result<RemovalJob, String> {
    if task_ids.is_empty() {
        return Err("choose the worktrees to remove".into());
    }
    let job = {
        let mut jobs = JOBS.lock().unwrap_or_else(|e| e.into_inner());
        if jobs.get(&st.data_dir).is_some_and(|j| j.running) {
            return Err("Hersir is removing worktrees already".into());
        }
        let job = RemovalJob { running: true, total: task_ids.len(), anyway, ..Default::default() };
        jobs.insert(st.data_dir.clone(), job.clone());
        job
    };
    let (st2, dir) = (st.clone(), st.data_dir.clone());
    let started = std::thread::Builder::new().name("hersir-remove-worktrees".into()).spawn(move || {
        let _ended = Ended(dir);
        run_removal(&st2, &task_ids, anyway);
    });
    if let Err(e) = started {
        if let Some(j) = JOBS.lock().unwrap_or_else(|e| e.into_inner()).get_mut(&st.data_dir) {
            j.running = false;
        }
        return Err(format!("couldn't start the removal: {e}"));
    }
    Ok(job)
}

/// The removal Settings → Data started last (running or ended), since Hersir started; None before the first.
pub fn removal(st: &AppState) -> Option<RemovalJob> {
    JOBS.lock().unwrap_or_else(|e| e.into_inner()).get(&st.data_dir).cloned()
}

/// HT-162: Stop on Settings → Data's removal: it ends after the worktree it is on, never in the middle of one (git's
/// removal of that one ends as it would, at the latest after `REMOVE_LIMIT`), and the ones after it stay. Returns the
/// removal as it is now, with `stopped`; None before the first. One that already ended stays as it was.
pub fn cancel_removal(st: &AppState) -> Option<RemovalJob> {
    let mut jobs = JOBS.lock().unwrap_or_else(|e| e.into_inner());
    let job = jobs.get_mut(&st.data_dir)?;
    if job.running {
        job.stopped = true;
    }
    Some(job.clone())
}

fn run_removal(st: &AppState, task_ids: &[String], anyway: bool) {
    let set = |f: &dyn Fn(&mut RemovalJob)| {
        if let Some(j) = JOBS.lock().unwrap_or_else(|e| e.into_inner()).get_mut(&st.data_dir) {
            f(j);
        }
    };
    let pass = pass_lock(st);
    let _held = pass.lock().unwrap_or_else(|e| e.into_inner());
    let found = match found_for(st, task_ids) {
        Ok(f) => f,
        Err(e) => {
            set(&|j| for id in task_ids {
                j.results.push(RemovedWorktree { task_id: id.clone(), identifier: id.clone(), removed: false, note: e.clone(), bytes: 0 });
                j.done += 1;
            });
            return;
        }
    };
    let stop = || JOBS.lock().unwrap_or_else(|e| e.into_inner()).get(&st.data_dir).is_some_and(|j| j.stopped);
    for id in task_ids {
        // HT-162: Stop is looked at between worktrees only, so none is half removed
        if stop() {
            break;
        }
        let identifier = found.iter().find(|(c, _)| c.task_id == *id).map(|(c, _)| c.identifier.clone()).unwrap_or_else(|| id.clone());
        set(&|j| j.current = Some(identifier.clone()));
        if let Some((_, wt)) = found.iter().find(|(c, _)| c.task_id == *id) {
            count_first(wt);
        }
        // a panic in one removal is that worktree's result, and the rest go on
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| remove_found(st, &found, id, anyway)))
            .unwrap_or_else(|_| RemovedWorktree { task_id: id.clone(), identifier: identifier.clone(), removed: false,
                                                  note: "kept its worktree: removing it failed".into(), bytes: 0 });
        set(&|j| {
            j.done += 1;
            if r.removed {
                j.removed += 1;
                j.freed += r.bytes;
            }
            j.results.push(r.clone());
        });
    }
    // Stop during the last one stopped nothing
    set(&|j| if j.done >= j.total {
        j.stopped = false;
    });
    (st.notify)(Note::RowsChanged("tasks"));
}

/// The message Remove anyway gives the stash entry of a card's uncommitted changes, as `git stash list` shows it.
pub fn stash_message(identifier: &str) -> String {
    format!("{identifier} leftover, removed in Settings")
}

/// "1 change", "3 changes".
fn plural(n: usize, word: &str) -> String {
    if n == 1 { word.to_string() } else { format!("{word}s") }
}

/// "1 commit", "3 commits".
fn count(n: usize, word: &str) -> String {
    format!("{n} {}", plural(n, word))
}

/// "a, b and c".
fn sentence(parts: &[String]) -> String {
    match parts.len() {
        0 => String::new(),
        1 => parts[0].clone(),
        n => format!("{} and {}", parts[..n - 1].join(", "), parts[n - 1]),
    }
}

/// A disk use as people read it, with at most one decimal: "23.4 GB", "20 GB", "512 KB".
pub fn size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let (mut v, mut unit) = (bytes as f64 / 1024.0, 0);
    while v >= 1024.0 && unit < UNITS.len() - 1 {
        v /= 1024.0;
        unit += 1;
    }
    let shown = format!("{v:.1}");
    format!("{} {}", shown.strip_suffix(".0").unwrap_or(&shown), UNITS[unit])
}

/// The disk space the files in `dir` take, as du counts it (their blocks), without following symlinks. On Windows, which
/// has no block count here, the sum of the files' sizes.
pub fn disk_use(dir: &Path) -> u64 {
    let mut total = 0;
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else { continue };
        for e in entries.flatten() {
            let Ok(m) = e.metadata() else { continue };
            total += used(&m);
            if m.is_dir() {
                todo.push(e.path());
            }
        }
    }
    total
}

/// What one entry takes on disk: its blocks.
#[cfg(unix)]
fn used(m: &std::fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    m.blocks() * 512
}

/// What one entry takes on disk: its size (a folder counts 0).
#[cfg(windows)]
fn used(m: &std::fs::Metadata) -> u64 {
    if m.is_dir() { 0 } else { m.len() }
}
