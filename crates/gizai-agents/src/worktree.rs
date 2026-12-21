//! One git worktree per task, on its own branch, so agents never touch the main checkout.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;

use crate::connection::{self, Problem, PushOver};
use crate::{AgentError, github};

#[derive(Debug, Clone, PartialEq)]
pub struct Worktree {
    pub path: PathBuf,
    pub branch: String,
    /// Made (or taken over) just now, for this card.
    pub created: bool,
    /// Set when it is a finished card's worktree taken over (`reuse`).
    pub reused: Option<Reused>,
}

/// Where a taken-over worktree comes from.
#[derive(Debug, Clone, PartialEq)]
pub struct Reused {
    /// Its folder before it moved.
    pub from: PathBuf,
    /// The commit it had checked out (the finished card's): its dependency folders were installed for that one.
    pub head: String,
}

/// Lowercase ASCII letters, digits and single dashes, at most `max` characters. Common accents are
/// folded ("Café" → "cafe", "Straße" → "strasse").
pub fn slug(title: &str, max: usize) -> String {
    let mut out = String::new();
    for c in title.chars().flat_map(char::to_lowercase) {
        let folded: &str = match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => "a", 'ç' => "c", 'è' | 'é' | 'ê' | 'ë' => "e",
            'ì' | 'í' | 'î' | 'ï' => "i", 'ñ' => "n", 'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' => "o",
            'ù' | 'ú' | 'û' | 'ü' => "u", 'ý' | 'ÿ' => "y", 'ß' => "ss",
            c if c.is_ascii_alphanumeric() => { out.push(c); continue; }
            _ => "-",
        };
        out.push_str(folded);
    }
    let mut tidy = String::new();
    for part in out.split('-').filter(|p| !p.is_empty()) {
        if !tidy.is_empty() { tidy.push('-'); }
        tidy.push_str(part);
    }
    tidy.chars().take(max).collect::<String>().trim_end_matches('-').to_string()
}

/// What every git command Hersir runs in a project's repository or a card's worktree starts with (GA-263): none of the
/// repository's hooks run (`core.hooksPath` points at a folder that can't be there) and no file system monitor program
/// (`core.fsmonitor`). Else a hook or an fsmonitor program set in the repository's git config, which an agent could have
/// put there, would run as you, outside what the agent's CLI allows and any sandbox, when Hersir commits, stashes,
/// fetches, pushes or makes a worktree. They are `-c` settings of that one command, which git hands on to the git
/// commands it starts itself (a worktree add's checkout, a push's pre-push): nothing in the repository changes, so your
/// own `git commit` there still runs its hooks.
pub const NO_HOOKS: [&str; 4] = ["-c", "core.hooksPath=/dev/null", "-c", "core.fsmonitor=false"];

/// What every `git status` and `git diff` Hersir runs in a project's repository or a card's worktree passes (GA-350):
/// git leaves submodules out, so it never looks inside one. A nested repository a run committed (a folder with a `.git`
/// of its own) is a submodule to git, a gitlink, and git's look inside one is a `git status` there with that
/// repository's own settings: a clean filter in its config would run as you, outside any sandbox. `card_git`'s
/// `GIT_DIR` doesn't help, as git gives a submodule its own. It is on the command line because that wins over an
/// `ignore` setting in the worktree's `.gitmodules`, which a run can write; `diff.ignoreSubmodules` in the config
/// doesn't. So Changes, the Editor and every count of uncommitted files leave a submodule out: the changes inside it,
/// and a new commit of it too. git add, git stash and git worktree's own check before a removal have no such option:
/// see `nested_repositories`.
pub const IGNORE_SUBMODULES: &str = "--ignore-submodules=all";

/// git in the folder `dir` (a project's repository or a card's worktree), the one way Hersir starts it there: with
/// `NO_HOOKS`, run in `dir` (`-C`). The caller adds the command and its arguments.
///
/// In a card's worktree (one in a folder of `card_folder`) git gets its folders from the project's repository
/// (`card_git`, GA-322): `GIT_DIR`, `GIT_COMMON_DIR` and `GIT_WORK_TREE`. So it reads neither the worktree's `.git` file
/// nor the `commondir` file in the worktree's own git folder, which an agent can write: Codex's sandbox may write that
/// folder for its commits, and a `commondir` pointing at a folder of the agent's own would give git its settings from
/// there, such as a filter that `git diff` and `git status` run, as you. When that repository doesn't vouch for the
/// worktree (`card_git` says why), git refuses at once, before it reads any repository's settings: `GIT_DIR` points at
/// a folder that can't be there. Hersir's own calls here (`git`, `stash_all`, a push) then give `card_git`'s reason.
pub fn git_command(dir: &Path) -> std::process::Command {
    command_in(dir).0
}

/// `git_command`, or why Hersir doesn't run git in `dir` (a card worktree its project's repository doesn't vouch for,
/// `card_git`), in words for after "Couldn't …: ", for a caller that shows why.
pub fn checked_git_command(dir: &Path) -> Result<std::process::Command, String> {
    match command_in(dir) {
        (_, Some(why)) => Err(why),
        (cmd, None) => Ok(cmd),
    }
}

/// `git_command`, and why Hersir doesn't run git in `dir` when it doesn't (in words for after "Couldn't …: ").
fn command_in(dir: &Path) -> (std::process::Command, Option<String>) {
    let mut cmd = crate::os::command("git");
    cmd.args(NO_HOOKS).arg("-C").arg(dir);
    let Some((wt, repo)) = card_of(dir) else { return (cmd, None) };
    match card_git(&repo, &wt) {
        Ok(g) => {
            cmd.env("GIT_DIR", for_git(&g.git_dir)).env("GIT_COMMON_DIR", for_git(&g.common_dir))
                .env("GIT_WORK_TREE", for_git(&g.work_tree));
            (cmd, None)
        }
        Err(why) => {
            cmd.env("GIT_DIR", nowhere()).env_remove("GIT_COMMON_DIR").env_remove("GIT_WORK_TREE");
            (cmd, Some(format!("Hersir doesn't run git in {}: {why}", wt.display())))
        }
    }
}

/// `p` as git takes a path: on Windows a path Windows was given whole (`\\?\C:\…`, `\\?\UNC\server\share\…`, what
/// `canonicalize` gives there) as the usual kind, so git can compare it with the folder it runs in; elsewhere as it is.
fn for_git(p: &Path) -> PathBuf {
    if !cfg!(windows) {
        return p.to_path_buf();
    }
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\UNC\") {
        Some(unc) => PathBuf::from(format!(r"\\{unc}")),
        None => PathBuf::from(s.strip_prefix(r"\\?\").unwrap_or(&s)),
    }
}

/// A git folder that can't be there, for a git that must not start (`command_in`): a folder inside `/dev/null` on Linux
/// and macOS, a name Windows doesn't allow on Windows.
fn nowhere() -> PathBuf {
    if cfg!(windows) { std::env::temp_dir().join("<no git folder>") } else { PathBuf::from("/dev/null/no-git-folder") }
}

/// `NO_HOOKS` as (key, value) pairs, for the git another program of Hersir's starts (gh: `connection::git_env`).
pub fn no_hooks_settings() -> Vec<(String, String)> {
    NO_HOOKS.iter().filter_map(|s| s.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

/// The folders card worktrees go in (`<data>/worktrees/<KEY>`, as they are on disk), each with the main checkout of its
/// project's repository (`card_folder`).
static CARD_FOLDERS: Mutex<Vec<(PathBuf, PathBuf)>> = Mutex::new(Vec::new());

/// GA-322: the worktrees in `base_dir` (`<data>/worktrees/<KEY>`) are card worktrees of the repository whose main
/// checkout is `repo`. From now on Hersir's git in one of them gets its git folders from that repository
/// (`git_command`). Hersir says so for each project when it starts, and at each card's start (`ensure_on`,
/// `reuse_on`); a later call for the same folder replaces the repository.
pub fn card_folder(base_dir: &Path, repo: &Path) {
    let base = on_disk(base_dir).unwrap_or_else(|| base_dir.to_path_buf());
    let mut list = CARD_FOLDERS.lock().unwrap_or_else(|e| e.into_inner());
    list.retain(|(b, _)| *b != base);
    list.push((base, repo.to_path_buf()));
}

/// The card worktree `dir` is (or is in), as it is on disk, with its project's repository: when `dir` is inside one of
/// `card_folder`'s folders, the folder of it right below that one.
fn card_of(dir: &Path) -> Option<(PathBuf, PathBuf)> {
    let list = CARD_FOLDERS.lock().unwrap_or_else(|e| e.into_inner());
    if list.is_empty() {
        return None;
    }
    let real = on_disk(dir)?;
    list.iter().rev().find_map(|(base, repo)| {
        let first = real.strip_prefix(base).ok()?.components().next()?;
        Some((base.join(first), repo.clone()))
    })
}

/// The git folders Hersir's git uses in a card's worktree (`card_git`).
#[derive(Debug, Clone, PartialEq)]
pub struct CardGit {
    /// `GIT_DIR`: the worktree's own folder in the repository's git folder (`<common>/worktrees/<name>`).
    pub git_dir: PathBuf,
    /// `GIT_COMMON_DIR`: the repository's shared git folder.
    pub common_dir: PathBuf,
    /// `GIT_WORK_TREE`: the worktree, as it is on disk.
    pub work_tree: PathBuf,
}

/// The repositories' shared git folders, by their main checkout (`common_dir`).
static COMMON_DIRS: Mutex<BTreeMap<PathBuf, PathBuf>> = Mutex::new(BTreeMap::new());

/// The shared git folder of the repository whose main checkout is `repo`, as it is on disk: what
/// `git rev-parse --git-common-dir` says there (the repository's own git config, not a worktree's). Kept once known.
fn common_dir(repo: &Path) -> Result<PathBuf, String> {
    if let Some(c) = COMMON_DIRS.lock().unwrap_or_else(|e| e.into_inner()).get(repo) {
        return Ok(c.clone());
    }
    // not `git_command`: `repo` is a main checkout, and one inside a card folder mustn't ask for its own folders
    let out = crate::os::command("git").args(NO_HOOKS).arg("-C").arg(repo)
        .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .env_remove("GIT_DIR").env_remove("GIT_COMMON_DIR").env_remove("GIT_WORK_TREE").output()
        .map_err(|e| format!("can't run git: {e}"))?;
    let said = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if !out.status.success() || said.is_empty() {
        return Err(format!("{} isn't a git repository", repo.display()));
    }
    let common = PathBuf::from(said).canonicalize().map_err(|e| format!("can't read the git folder of {}: {e}", repo.display()))?;
    COMMON_DIRS.lock().unwrap_or_else(|e| e.into_inner()).insert(repo.to_path_buf(), common.clone());
    Ok(common)
}

/// The git folders of the worktree at `wt` (its top folder) in the repository whose main checkout is `repo`, from that
/// repository alone (GA-322): its shared git folder (`common_dir`), and the one folder in its `worktrees/` whose
/// `gitdir` file points at `wt/.git`. The worktree's `.git` file and the `commondir` file don't count: an agent can
/// write both. An error says why not, in words for after "…: ": no folder there points at `wt` (or more than one
/// does), or the worktree's folder has a git config of its own (`config.worktree`, which git reads in a repository with
/// `extensions.worktreeConfig`, so Hersir's git would too).
pub fn card_git(repo: &Path, wt: &Path) -> Result<CardGit, String> {
    let g = find_card_git(repo, wt)?;
    if own_config(&g.git_dir) {
        return Err(format!("its git folder has a git config of its own ({}), whose settings can start programs",
                           g.git_dir.join("config.worktree").display()));
    }
    Ok(g)
}

/// `card_git` without its look at `config.worktree`.
fn find_card_git(repo: &Path, wt: &Path) -> Result<CardGit, String> {
    let common = common_dir(repo)?;
    let work_tree = wt.canonicalize().map_err(|e| format!("it isn't there ({e})"))?;
    let entries = std::fs::read_dir(common.join("worktrees"))
        .map_err(|_| format!("it isn't a worktree of {}", repo.display()))?;
    let mut found: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|d| points_at(d, &work_tree)).collect();
    let git_dir = match found.len() {
        0 => return Err(format!("no folder in {} points at it, so it isn't a worktree of {} any more (or its git folder's gitdir \
                                 file was changed)", common.join("worktrees").display(), repo.display())),
        1 => found.remove(0),
        _ => return Err(format!("more than one folder in {} points at it ({})", common.join("worktrees").display(),
                                found.iter().map(|d| d.display().to_string()).collect::<Vec<_>>().join(", "))),
    };
    Ok(CardGit { git_dir, common_dir: common, work_tree })
}

/// Whether the worktree's folder `git_dir` in a repository's git folder has a git config of its own (`config.worktree`,
/// a file or anything else by that name).
fn own_config(git_dir: &Path) -> bool {
    std::fs::symlink_metadata(git_dir.join("config.worktree")).is_ok()
}

/// Whether the `gitdir` file of `admin` (a folder in a repository's `worktrees/`) points at `work_tree/.git`: git
/// writes the worktree's path as it is on disk, or one relative to `admin` (`worktree.useRelativePaths`). The `.git`
/// in it isn't followed: the worktree's own folder must be `work_tree`.
fn points_at(admin: &Path, work_tree: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(admin.join("gitdir")) else { return false };
    let written = PathBuf::from(text.trim_end_matches(['\n', '\r']));
    let path = if written.is_absolute() { written } else { admin.join(written) };
    path.file_name().is_some_and(|n| n == ".git") && path.parent().and_then(|p| p.canonicalize().ok()).as_deref() == Some(work_tree)
}

/// GA-322: what is wrong with the git folder of the card worktree `wt` of the repository whose main checkout is `repo`,
/// in a sentence or two for the card's hold; None when nothing is. Checked before a run starts and once it has ended
/// (Codex's sandbox may write the worktree's own folder in the repository's git folder, for its commits):
/// - that folder is still the worktree's (`card_git`: its `gitdir` points at the worktree), with no `config.worktree`;
/// - its `commondir` says `../..`, the repository's git folder: anything else makes git read its settings, and the
///   programs they start, from another folder;
/// - the worktree's `.git` points at that folder.
///
/// Hersir's own git doesn't read the last two (`git_command`), but yours does: in a terminal, your editor or another
/// program.
pub fn git_folder_problem(repo: &Path, wt: &Path) -> Option<String> {
    let g = match find_card_git(repo, wt) {
        Ok(g) => g,
        Err(why) => return Some(format!("Hersir doesn't run git in this card's worktree {}: {why}. Remove the worktree, or set it right \
                                         with git worktree repair in {}, then take the hold off.", wt.display(), repo.display())),
    };
    if own_config(&g.git_dir) {
        return Some(format!("The card's worktree has a git config of its own now ({}), whose settings can start programs, so Hersir \
                             doesn't run git there; don't run git there yourself either. Delete that file, or remove the worktree, \
                             then take the hold off.", g.git_dir.join("config.worktree").display()));
    }
    let commondir = g.git_dir.join("commondir");
    if std::fs::read_to_string(&commondir).ok().as_deref().map(str::trim) != Some("../..") {
        return Some(format!("{} no longer says ../.., so git in this card's worktree would read its settings, and the programs they \
                             start, from another folder. Hersir's git doesn't follow it; don't run git there yourself: write ../.. \
                             back into that file, or remove the worktree, then take the hold off.", commondir.display()));
    }
    if !gitfile_points_at(&g.work_tree, &g.git_dir) {
        return Some(format!("{} no longer points at {}, so git in this card's worktree would use another git folder. Hersir's git \
                             doesn't follow it; don't run git there yourself: run git worktree repair in {}, or remove the \
                             worktree, then take the hold off.", g.work_tree.join(".git").display(), g.git_dir.display(),
                            repo.display()));
    }
    None
}

/// `git_folder_problem` for the folder `dir` when it is (or is in) a card worktree (`card_folder`), before Hersir starts
/// a program of yours there that runs git itself, such as your editor or a terminal's shell. None for any other folder.
pub fn card_problem(dir: &Path) -> Option<String> {
    let (wt, repo) = card_of(dir)?;
    git_folder_problem(&repo, &wt)
}

/// Whether the `.git` file of the worktree at `work_tree` says `gitdir: <git_dir>` (absolute, or relative to the
/// worktree), and is a file, not a folder or a link.
fn gitfile_points_at(work_tree: &Path, git_dir: &Path) -> bool {
    let file = work_tree.join(".git");
    if !std::fs::symlink_metadata(&file).is_ok_and(|m| m.is_file()) {
        return false;
    }
    let Ok(text) = std::fs::read_to_string(&file) else { return false };
    let Some(written) = text.lines().next().and_then(|l| l.strip_prefix("gitdir:")).map(str::trim) else { return false };
    let written = PathBuf::from(written);
    let path = if written.is_absolute() { written } else { work_tree.join(written) };
    path.canonicalize().ok().zip(git_dir.canonicalize().ok()).is_some_and(|(a, b)| a == b)
}

pub(crate) fn git(repo: &Path, args: &[&str]) -> Result<String, AgentError> {
    Ok(String::from_utf8_lossy(&git_bytes(repo, args)?).trim_end().to_string())
}

/// `git`'s output as git wrote it, not read as text: for paths, which needn't be UTF-8 (`gitlinks`, GA-357).
fn git_bytes(repo: &Path, args: &[&str]) -> Result<Vec<u8>, AgentError> {
    let (mut cmd, refused) = command_in(repo);
    if let Some(why) = refused {
        return Err(AgentError::Git(why));
    }
    let out = cmd.args(args).output()
        .map_err(|e| AgentError::Git(format!("can't run git: {e}")))?;
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err(AgentError::Git(String::from_utf8_lossy(&out.stderr).trim().to_string()))
    }
}

/// One lock per repository, for `one_at_a_time`.
static REPOSITORIES: Mutex<BTreeMap<PathBuf, Arc<Mutex<()>>>> = Mutex::new(BTreeMap::new());

/// Runs `work` under the lock of `repo`'s worktrees, for every git command that lists or changes them. Cards of one
/// repository start side by side (GA-191), and those commands read every entry in `.git/worktrees`, so they fail on the
/// half-made entry of a `git worktree add` that is still running: `failed to read .git/worktrees/…/commondir` (GA-242).
/// Cards of other repositories don't wait.
///
/// The lock belongs to the repository's shared git folder (`copies::git_folder`), so every spelling of its path shares
/// it, and so does a call from one of its worktrees (`copies::remove`'s list). It can't be taken twice: inside `work`,
/// list with `list_worktrees`. It can wait for another card's whole checkout, so call it off the async threads.
pub(crate) fn one_at_a_time<T>(repo: &Path, work: impl FnOnce() -> T) -> T {
    let key = crate::copies::git_folder(repo).or_else(|| repo.canonicalize().ok()).unwrap_or_else(|| repo.to_path_buf());
    let lock = REPOSITORIES.lock().unwrap_or_else(|e| e.into_inner()).entry(key).or_default().clone();
    let _one = lock.lock().unwrap_or_else(|e| e.into_inner());
    work()
}

/// (path, branch) for every worktree of the repo, its main checkout first.
pub(crate) fn worktrees(repo: &Path) -> Result<Vec<(PathBuf, Option<String>)>, AgentError> {
    one_at_a_time(repo, || list_worktrees(repo))
}

/// `worktrees`, for a caller that holds the repository's lock (`one_at_a_time`).
fn list_worktrees(repo: &Path) -> Result<Vec<(PathBuf, Option<String>)>, AgentError> {
    let mut out = vec![];
    let mut cur: Option<PathBuf> = None;
    for line in git(repo, &["worktree", "list", "--porcelain"])?.lines() {
        if let Some(p) = line.strip_prefix("worktree ") {
            if let Some(prev) = cur.take() { out.push((prev, None)); }
            cur = Some(PathBuf::from(p));
        } else if let Some(b) = line.strip_prefix("branch refs/heads/") {
            if let Some(p) = cur.take() { out.push((p, Some(b.to_string()))); }
        }
    }
    if let Some(p) = cur { out.push((p, None)); }
    Ok(out)
}

pub(crate) fn same(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

/// The branch a new card works on: `hersir/<identifier>-<slug of its title>` (GA-249; `gizai/…` before 0.17.0).
pub fn branch_name(identifier: &str, title: &str) -> String {
    let s = slug(title, 40);
    if s.is_empty() { format!("hersir/{}", identifier.to_lowercase()) } else { format!("hersir/{}-{s}", identifier.to_lowercase()) }
}

/// The branch a card works on: the one it has (`has`, the card's branch), else a new one (`branch_name`). So a card
/// keeps its branch, a `gizai/` one from before 0.17.0 too, also after its worktree was removed or its title changed.
pub fn card_branch(has: Option<&str>, identifier: &str, title: &str) -> String {
    match has.map(str::trim).filter(|b| !b.is_empty()) {
        Some(b) => b.to_string(),
        None => branch_name(identifier, title),
    }
}

/// The task's worktree at `base_dir/<identifier>` on branch `hersir/<identifier>-<slug>` (`branch_name`): `ensure_on`
/// that branch.
pub fn ensure(repo: &Path, base_dir: &Path, identifier: &str, title: &str, default_branch: &str) -> Result<Worktree, AgentError> {
    ensure_on(repo, base_dir, identifier, &branch_name(identifier, title), default_branch)
}

/// The card's worktree at `base_dir/<identifier>` on `branch` (`card_branch`): reused when it already exists, else
/// created (on the existing branch if there is one, or a new branch off `default_branch`). From now on Hersir's git in
/// `base_dir`'s worktrees gets its git folders from `repo` (`card_folder`).
pub fn ensure_on(repo: &Path, base_dir: &Path, identifier: &str, branch: &str, default_branch: &str) -> Result<Worktree, AgentError> {
    card_folder(base_dir, repo);
    match git(repo, &["rev-parse", "--is-inside-work-tree"]) {
        Ok(s) if s == "true" => {}
        _ => return Err(AgentError::NotGitRepo(repo.to_path_buf())),
    }
    let path = base_dir.join(identifier);
    let branch = branch.to_string();
    // the list and the add under one hold, so two starts can't both decide on what they read before the other's add
    one_at_a_time(repo, || {
        let list = list_worktrees(repo)?;

        if path.exists() {
            return match list.iter().find(|(p, _)| same(p, &path)) {
                Some((_, b)) => Ok(Worktree { path, branch: b.clone().unwrap_or(branch), created: false, reused: None }),
                None => Err(AgentError::Git(format!("{} exists but is not a worktree of this repository", path.display()))),
            };
        }
        std::fs::create_dir_all(base_dir)?;
        let path_s = path.to_string_lossy().to_string();
        let exists = git(repo, &["rev-parse", "--verify", "--quiet", &format!("refs/heads/{branch}")]).is_ok();
        if exists {
            if let Some((p, _)) = list.iter().find(|(_, b)| b.as_deref() == Some(branch.as_str())) {
                return Err(AgentError::Git(format!("branch {branch} is already checked out at {}", p.display())));
            }
            git(repo, &["worktree", "add", &path_s, &branch])?;
        } else {
            // --no-track: a branch started from a remote's main must not push to it
            git(repo, &["worktree", "add", "--no-track", "-b", &branch, &path_s, default_branch])?;
        }
        Ok(Worktree { path, branch, created: true, reused: None })
    })
}

/// A card without a worktree takes over `from`, the worktree of a finished card, so its build stays warm. The folder
/// moves to `base_dir/<identifier>` and switches to the card's branch (made from `start` when the card has none yet).
/// Then nothing of the finished card is left (`git clean -dx`: untracked and ignored files go) except the paths in
/// `keep`, relative to the worktree: the copied folders and the installed dependencies, such as node_modules/ and
/// target/. Refuses a worktree with uncommitted work (`work_files`; HT-168: Hersir's scratch and a change of a file's
/// mode alone don't count, and are undone first, `tidy`), or with a nested repository
/// (`nested_repositories`, GA-350) or a submodule whose folder name isn't valid UTF-8 (`NOT_UTF8_SUBMODULE`, GA-357)
/// or isn't in NFC (`TWO_WAY_SUBMODULE`, GA-361), and puts it back when switching fails.
/// On a new card's branch (`branch_name`); `reuse_on` takes the card's own.
pub fn reuse(repo: &Path, from: &Path, base_dir: &Path, identifier: &str, title: &str, start: &str, keep: &[String]) -> Result<Worktree, AgentError> {
    reuse_on(repo, from, base_dir, identifier, &branch_name(identifier, title), start, keep)
}

/// `reuse` onto `branch` (`card_branch`: the card's own branch, else a new one).
pub fn reuse_on(repo: &Path, from: &Path, base_dir: &Path, identifier: &str, branch: &str, start: &str, keep: &[String]) -> Result<Worktree, AgentError> {
    card_folder(base_dir, repo);
    let path = base_dir.join(identifier);
    let branch = branch.to_string();
    // the list up to the branch switch under one hold, so two starts can't take over the same worktree
    let head = one_at_a_time(repo, || {
        if path.exists() {
            return Err(AgentError::Git(format!("{} already exists", path.display())));
        }
        let list = list_worktrees(repo)?;
        if let Some((p, _)) = list.iter().find(|(_, b)| b.as_deref() == Some(branch.as_str())) {
            return Err(AgentError::Git(format!("branch {branch} is already checked out at {}", p.display())));
        }
        if !list.iter().any(|(p, _)| same(p, from)) {
            return Err(AgentError::Git(format!("{} is not a worktree of this repository", from.display())));
        }
        // GA-350: never one with a nested repository, whose own settings git could run (git worktree move refuses one too).
        // GA-357: nor one with a submodule whose folder name isn't valid UTF-8 ("<from>: " and `NOT_UTF8_SUBMODULE`), or
        // GA-361: isn't in NFC (`TWO_WAY_SUBMODULE`), found in the index before any other git there; a nested repository
        // is still said after uncommitted changes, as before
        let nested = nested_repositories(from).map_err(|e| name_said(&from.display().to_string(), e))?;
        if !work_files(from)?.is_empty() {
            return Err(AgentError::Git(format!("{} has uncommitted changes", from.display())));
        }
        if !nested.is_empty() {
            return Err(AgentError::Git(format!("{} has {}, whose own settings git could run", from.display(), nested_said(&nested))));
        }
        // HT-168: the finished card's scratch goes, and a file whose mode alone changed gets its mode back, so neither comes
        // along into the new card's commits
        tidy(from)?;
        let head = git(from, &["rev-parse", "HEAD"])?;
        std::fs::create_dir_all(base_dir)?;
        git(repo, &["worktree", "move", &from.to_string_lossy(), &path.to_string_lossy()])?;
        let switched = if git(repo, &["rev-parse", "--verify", "--quiet", &format!("refs/heads/{branch}")]).is_ok() {
            git(&path, &["checkout", "--quiet", &branch])
        } else {
            // --no-track: a branch started from a remote's main must not push to it
            git(&path, &["checkout", "--quiet", "--no-track", "-b", &branch, start])
        };
        if let Err(e) = switched {
            let _ = git(repo, &["worktree", "move", &path.to_string_lossy(), &from.to_string_lossy()]);
            return Err(e);
        }
        Ok(head)
    })?;
    // outside the lock: emptying a big worktree takes a while, and it is this card's worktree now
    let mut args: Vec<String> = ["clean", "-d", "-x", "--force", "--quiet"].map(String::from).to_vec();
    for k in keep {
        let k = k.trim().trim_start_matches("./").trim_matches('/');
        if !k.is_empty() {
            args.extend(["-e".to_string(), format!("/{k}")]);
        }
    }
    git(&path, &args.iter().map(String::as_str).collect::<Vec<_>>())?;
    Ok(Worktree { path, branch, created: true, reused: Some(Reused { from: from.to_path_buf(), head }) })
}

/// Gizai's note that a worktree still has to be prepared, in the worktree's own git folder (.git/worktrees/<name>):
/// out of git status's sight, and gone with the worktree.
const UNPREPARED: &str = "gizai-unprepared";

/// A worktree that still has to be prepared (see `mark_unprepared`).
#[derive(Debug, Clone, PartialEq)]
pub struct Unprepared {
    /// The commit its dependency folders were installed for, when it was taken over (`Reused::head`).
    pub since: Option<String>,
}

/// Notes that the worktree at `wt` still has to be prepared: it was just made or taken over. The note stays until
/// `mark_prepared`, so a preparation that failed runs again at the next start.
pub fn mark_unprepared(wt: &Path, since: Option<&str>) -> Result<(), AgentError> {
    let dir = PathBuf::from(git(wt, &["rev-parse", "--absolute-git-dir"])?);
    std::fs::write(dir.join(UNPREPARED), since.unwrap_or_default())?;
    Ok(())
}

/// Whether the worktree at `wt` still has to be prepared.
pub fn unprepared(wt: &Path) -> Option<Unprepared> {
    let dir = PathBuf::from(git(wt, &["rev-parse", "--absolute-git-dir"]).ok()?);
    let since = std::fs::read_to_string(dir.join(UNPREPARED)).ok()?;
    let since = since.trim();
    Some(Unprepared { since: (!since.is_empty()).then(|| since.to_string()) })
}

pub fn mark_prepared(wt: &Path) -> Result<(), AgentError> {
    let dir = PathBuf::from(git(wt, &["rev-parse", "--absolute-git-dir"])?);
    match std::fs::remove_file(dir.join(UNPREPARED)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

/// The folders of the repository's git folder that a commit in the worktree at `wt` writes, absolute, for a sandbox
/// that lets an agent commit and push its branch there and no more (Codex's writable roots, GA-263): `objects`, `refs`
/// and `logs` of the shared git folder, and the worktree's own folder in it (`worktrees/<name>`: its index, HEAD and
/// FETCH_HEAD). Never the git folder itself, nor `config`, `hooks`, `info` or another worktree's folder, so the agent
/// can't add a hook or a setting that starts a program. Only the folders that are there.
///
/// Also `reftable`, only in a repository that keeps its refs there (`git clone --ref-format=reftable`): its commits
/// update their branch in it, not in `refs`. Checked in Codex 0.163.0's sandbox: `git add`, `git commit`, `git push`
/// and `git fetch` work with these; `refs/remotes/<remote>/<branch>` takes the push. What still touches the git folder
/// itself fails without stopping the work: a commit also deletes a ref, which wants `packed-refs.lock` (git says it
/// couldn't and the commit stays, exit 0), and `git push -u` can't write the branch's upstream into `config` (the push
/// goes, exit 0). With rerere on in your git config a commit would make `rr-cache` and fail (exit 128, after the
/// commit): a Codex run's own git goes without it (`rerere.enabled=false` in `cli::TaskRun::git_config`).
pub fn commit_dirs(wt: &Path) -> Result<Vec<PathBuf>, AgentError> {
    let common = PathBuf::from(git(wt, &["rev-parse", "--path-format=absolute", "--git-common-dir"])?);
    let own = PathBuf::from(git(wt, &["rev-parse", "--absolute-git-dir"])?);
    let mut dirs: Vec<PathBuf> = ["objects", "refs", "logs", "reftable"].iter().map(|d| common.join(d)).collect();
    // a linked worktree's own folder; a main checkout has none apart from the shared one, which never goes in
    if own.parent() == Some(common.join("worktrees").as_path()) {
        dirs.push(own);
    }
    Ok(dirs.into_iter().filter(|d| d.is_dir()).collect())
}

/// The folder at a card's worktree root where its runs keep the screenshots and the preview's files (GA-182,
/// `screenshots::dir`, `preview::dir`). A run's throwaway files go to its own short temp folder outside the worktree
/// (`prepare_run_temp`, GA-210), and here only when that one can't be used.
pub const TEMP_DIR: &str = ".gizai-tmp";
/// The line in the repository's `info/exclude` that keeps `.gizai-tmp` out of git status.
pub const TEMP_EXCLUDE: &str = "/.gizai-tmp/";

/// One look-and-add of the exclude line at a time: runs of the same repository can start together.
static EXCLUDING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Gets the worktree's own `.gizai-tmp` ready for a run and returns it: the screenshots and the preview go there, and
/// the run's throwaway files when its own temp folder can't be used (`prepare_run_temp`). First `/.gizai-tmp/` goes into
/// the repository's `info/exclude` (`exclude_temp`), then the folder is made, empty: a run Gizai couldn't follow to its
/// end (Gizai quit or crashed) can have left files in it. Something else by that name, such as a link, is removed,
/// never followed.
pub fn prepare_temp(wt: &Path) -> Result<PathBuf, AgentError> {
    let common = PathBuf::from(git(wt, &["rev-parse", "--path-format=absolute", "--git-common-dir"])?);
    exclude_temp(&common)?;
    let dir = wt.join(TEMP_DIR);
    if std::fs::symlink_metadata(&dir).is_ok_and(|m| !m.is_dir()) {
        std::fs::remove_file(&dir)?;
    }
    std::fs::create_dir_all(&dir)?;
    empty_temp(wt)?;
    Ok(dir)
}

/// HT-19: the line in the repository's `info/exclude` that keeps Claude Code's local settings
/// (`claude_settings::LOCAL_SETTINGS`) out of git status, so no commit in a card's worktree takes them along.
pub const CLAUDE_LOCAL_EXCLUDE: &str = "/.claude/settings.local.json";

/// HT-19: keeps `.claude/settings.local.json` out of git in the repository of the worktree `wt` and in all its
/// worktrees (`CLAUDE_LOCAL_EXCLUDE` in `info/exclude`). A file git already tracks stays tracked, as git does.
pub fn exclude_claude_local(wt: &Path) -> Result<(), AgentError> {
    let common = PathBuf::from(git(wt, &["rev-parse", "--path-format=absolute", "--git-common-dir"])?);
    exclude(&common, CLAUDE_LOCAL_EXCLUDE)
}

/// HT-19: a new card's worktree `wt` gets the linked folder's `.claude/settings.local.json` (`main`: the project's own
/// checkout), as it gets its `vendor/` and `node_modules/`, so the project's local Claude Code settings apply to the
/// agents' runs too. First the file goes out of git's sight (`exclude_claude_local`), so it is in none of the card's
/// commits. Only a file is copied (a link is followed), never over one already in the worktree nor through a `.claude`
/// that isn't a folder. Returns whether it copied it.
pub fn copy_claude_local(main: &Path, wt: &Path) -> Result<bool, AgentError> {
    let from = main.join(crate::claude_settings::LOCAL_SETTINGS);
    let to = wt.join(crate::claude_settings::LOCAL_SETTINGS);
    // never through a `.claude` link of the branch's, which could point anywhere
    let link = std::fs::symlink_metadata(wt.join(".claude")).is_ok_and(|m| !m.is_dir());
    if !std::fs::metadata(&from).is_ok_and(|m| m.is_file()) || std::fs::symlink_metadata(&to).is_ok() || link {
        return Ok(false);
    }
    exclude_claude_local(wt)?;
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::copy(&from, &to)?;
    Ok(true)
}

/// Adds `/.gizai-tmp/` to `info/exclude` in the repository's common git folder `common` (shared by the main checkout
/// and every worktree, so none of them shows the folder), unless a line already says it. `.gitignore` is never touched.
pub fn exclude_temp(common: &Path) -> Result<(), AgentError> {
    exclude(common, TEMP_EXCLUDE)
}

/// Adds the line `line` (`/.gizai-tmp/`, the Editor's `/.idea/`) to `info/exclude` in the repository's common git folder
/// `common`, unless a line already says it: git status of the main checkout and of every worktree leaves out what it
/// names. `.gitignore` is never touched.
pub fn exclude(common: &Path, line: &str) -> Result<(), AgentError> {
    let _one = EXCLUDING.lock().unwrap_or_else(|e| e.into_inner());
    let info = common.join("info");
    std::fs::create_dir_all(&info)?;
    let file = info.join("exclude");
    let text = match std::fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    if text.lines().any(|l| l.trim() == line) {
        return Ok(());
    }
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&file)?;
    let sep = if text.is_empty() || text.ends_with('\n') { "" } else { "\n" };
    write!(f, "{sep}{line}\n")?;
    Ok(())
}

/// Empties the worktree's `.gizai-tmp` once a run has ended, however it ended (finished, Stop, a limit). The folder
/// stays and goes with the worktree. Links in it are removed, never followed; one link or file in the folder's place
/// is removed. Goes on past what it can't remove, and returns the first error.
pub fn empty_temp(wt: &Path) -> Result<(), AgentError> {
    Ok(empty_dir(&wt.join(TEMP_DIR))?)
}

/// Empties the folder `dir`, which stays (see `empty_temp`). Nothing there is fine.
fn empty_dir(dir: &Path) -> std::io::Result<()> {
    match std::fs::symlink_metadata(dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
        Ok(m) if !m.is_dir() => return remove_link(dir),
        Ok(_) => {}
    }
    let mut first: Option<std::io::Error> = None;
    for entry in std::fs::read_dir(dir)? {
        let done = entry.and_then(|e| {
            let path = e.path();
            if e.file_type()?.is_dir() { std::fs::remove_dir_all(&path) } else { remove_link(&path) }
        });
        if let Err(e) = done {
            first.get_or_insert(e);
        }
    }
    first.map_or(Ok(()), Err)
}

/// Removes the file or link at `path`, never what a link points to. On Windows a link to a folder (a symlink or a
/// junction) goes as a folder.
fn remove_link(path: &Path) -> std::io::Result<()> {
    let removed = std::fs::remove_file(path);
    if cfg!(windows) && removed.is_err() && std::fs::remove_dir(path).is_ok() {
        return Ok(());
    }
    removed
}

/// The environment that points a run's temp files at `dir`: TMPDIR, TMP and TEMP.
pub fn temp_env(dir: &Path) -> Vec<(String, String)> {
    ["TMPDIR", "TMP", "TEMP"].iter().map(|k| (k.to_string(), dir.display().to_string())).collect()
}

// GA-210: a run's temp folder is short and outside the worktree. Chromium makes its single-instance socket in
// `$TMPDIR/org.chromium.Chromium.XXXXXX/SingletonSocket`, and a socket path must be shorter than 108 bytes (104 on
// macOS): under `<data>/worktrees/<KEY>/<card>/.gizai-tmp` the agents' browser couldn't start. A temp folder inside the
// worktree was also inside Gizai's data folder and a git repository, which some tests refuse, and git run there found
// the card's repository.

/// The longest part of a worktree's folder name its run's temp folder keeps: a card name with a key of 6 letters and a
/// number of 7 digits (`EUQRST-1234567`), so the folder's path stays at most 50 characters.
const RUN_TEMP_NAME: usize = 14;

/// Where the runs' temp folders go: `/var/tmp/hersir-<uid>` on Linux and macOS, on disk (`/tmp` is in memory on many
/// systems, and files there count toward the runs' memory limit, GA-202), outside Hersir's data folder and any git
/// repository; on Windows `hersir` in your own temp folder. Before GA-434 it was `gizai` in their place
/// (`older_temp_base`).
pub fn temp_base() -> PathBuf {
    #[cfg(unix)]
    {
        // SAFETY: getuid has no preconditions.
        PathBuf::from(format!("/var/tmp/hersir-{}", unsafe { libc::getuid() }))
    }
    #[cfg(not(unix))]
    {
        std::env::temp_dir().join("hersir")
    }
}

/// GA-434: where a Hersir from before GA-434 kept the runs' temp folders that now go in `base`: `base` with `gizai` for
/// the `hersir` its name starts with (`/var/tmp/hersir-1000` → `/var/tmp/gizai-1000`, `%TEMP%\hersir` → `%TEMP%\gizai`).
/// None for a `base` of another name, like a test's own folder. What a worktree has left there is treated as its folder
/// in `base` is: emptied once a run of it ends (`empty_run_temp`), and removed when the worktree goes or moves to another
/// card (`remove_run_temp`, `remove_card_worktree_with`). New runs never use it.
pub fn older_temp_base(base: &Path) -> Option<PathBuf> {
    let name = base.file_name()?.to_str()?;
    let rest = name.strip_prefix("hersir")?;
    (rest.is_empty() || rest.starts_with('-')).then(|| base.with_file_name(format!("gizai{rest}")))
}

/// The run's temp folder of the worktree at `wt`, in `base` (`temp_base`): the worktree's folder name and the first 8
/// hex digits of the SHA-256 of its path as it is on disk, like `/var/tmp/hersir-1000/DSO-30-1a2b3c4d`. The hash keeps
/// worktrees of the same name apart: Hersir's tests use the same card names in many data folders at once.
pub fn run_temp_in(base: &Path, wt: &Path) -> PathBuf {
    use sha2::{Digest, Sha256};
    let name: String = wt.file_name().unwrap_or_default().to_string_lossy().chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .take(RUN_TEMP_NAME).collect();
    let real = on_disk(wt).unwrap_or_else(|| wt.to_path_buf());
    let hex: String = Sha256::digest(real.to_string_lossy().as_bytes()).iter().take(4).map(|b| format!("{b:02x}")).collect();
    base.join(format!("{name}-{hex}"))
}

/// Gets the run's temp folder of the worktree at `wt` ready in `base` (`run_temp_in`) and returns it. `base` is made
/// with mode 0700 (Linux and macOS); one that is already there is used only when it is a real folder (not a link),
/// yours and closed to others. Then the folder is made, empty: a run Gizai couldn't follow to its end can have left
/// files in it. A link or file in its place is removed, never followed. An error says why it can't be used, in plain
/// words: the run then gets `<wt>/.gizai-tmp` (`prepare_temp`), as before.
pub fn prepare_run_temp(base: &Path, wt: &Path) -> Result<PathBuf, String> {
    if let Err(e) = make_private_dir(base) && e.kind() != std::io::ErrorKind::AlreadyExists {
        return Err(format!("couldn't make {}: {e}", base.display()));
    }
    if let Some(why) = base_problem(base) {
        return Err(why);
    }
    let dir = run_temp_in(base, wt);
    if std::fs::symlink_metadata(&dir).is_ok_and(|m| !m.is_dir()) {
        remove_link(&dir).map_err(|e| format!("couldn't remove what is in the place of {}: {e}", dir.display()))?;
    }
    if let Err(e) = make_private_dir(&dir) && e.kind() != std::io::ErrorKind::AlreadyExists {
        return Err(format!("couldn't make {}: {e}", dir.display()));
    }
    empty_dir(&dir).map_err(|e| format!("couldn't empty {}: {e}", dir.display()))?;
    Ok(dir)
}

/// Empties the run's temp folder of the worktree at `wt` in `base` once its run has ended, however it ended (finished,
/// Stop, a limit), the way `empty_temp` empties `.gizai-tmp`: links in it are removed, never followed, and the folder
/// stays until the worktree goes. Only in a `base` that is still a real folder of yours, closed to others: else the
/// error says why, and nothing is touched. Nothing there is fine. The worktree's folder in `older_temp_base` is emptied
/// the same way, with the same checks; it holds only throwaway files, so its errors don't count.
pub fn empty_run_temp(base: &Path, wt: &Path) -> Result<(), AgentError> {
    if let Some(older) = older_temp_base(base) {
        let _ = empty_in_base(&older, wt);
    }
    empty_in_base(base, wt)
}

fn empty_in_base(base: &Path, wt: &Path) -> Result<(), AgentError> {
    if !base_there(base)? {
        return Ok(());
    }
    Ok(empty_dir(&run_temp_in(base, wt))?)
}

/// Removes the run's temp folder of the worktree at `wt` from `base`, with everything in it, when the worktree goes
/// (`remove_card_worktree_with`) or moves to another card (`reuse`). Links in it are removed, never followed. Only in a
/// `base` that is still a real folder of yours, closed to others: else the error says why, and nothing is touched.
/// Nothing there is fine. Its folder in `older_temp_base` goes the same way, with the same checks; its errors don't
/// count.
pub fn remove_run_temp(base: &Path, wt: &Path) -> Result<(), AgentError> {
    if let Some(older) = older_temp_base(base) {
        let _ = remove_from_base(&older, &run_temp_in(&older, wt));
    }
    remove_from_base(base, &run_temp_in(base, wt))
}

fn remove_from_base(base: &Path, dir: &Path) -> Result<(), AgentError> {
    if !base_there(base)? {
        return Ok(());
    }
    match std::fs::symlink_metadata(dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
        Ok(m) if m.is_dir() => Ok(std::fs::remove_dir_all(dir)?),
        Ok(_) => Ok(remove_link(dir)?),
    }
}

/// Makes the folder `dir` (not its parents), with mode 0700 on Linux and macOS, whatever the umask.
fn make_private_dir(dir: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        std::fs::DirBuilder::new().mode(0o700).create(dir)?;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir(dir)
    }
}

/// Why the runs' temp folders can't go in `base`, in plain words, if they can't: it is a link or a file, or (Linux and
/// macOS) someone else's folder, or one others may open. Anyone may make a folder in `/var/tmp`, so another user could
/// have put one there, or a link to a folder of yours.
fn base_problem(base: &Path) -> Option<String> {
    let m = match std::fs::symlink_metadata(base) {
        Ok(m) => m,
        Err(e) => return Some(format!("couldn't read {}: {e}", base.display())),
    };
    if m.file_type().is_symlink() {
        return Some(format!("{} is a link", base.display()));
    }
    if !m.is_dir() {
        return Some(format!("{} is not a folder", base.display()));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // SAFETY: getuid has no preconditions.
        if m.uid() != unsafe { libc::getuid() } {
            return Some(format!("{} belongs to another user", base.display()));
        }
        if m.mode() & 0o077 != 0 {
            return Some(format!("{} is open to other users (mode {:o}, not 700)", base.display(), m.mode() & 0o777));
        }
    }
    None
}

/// Whether `base` is there: false when it isn't, an error when it is but the runs' temp folders can't go in it
/// (`base_problem`), so Gizai leaves it alone.
fn base_there(base: &Path) -> Result<bool, AgentError> {
    if std::fs::symlink_metadata(base).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
        return Ok(false);
    }
    match base_problem(base) {
        Some(why) => Err(AgentError::Io(std::io::Error::other(format!("{why}, so Hersir left it alone")))),
        None => Ok(true),
    }
}

/// Whether `path` is inside `dir` (Gizai's worktree folder, or one project's part of it), as they are on disk.
pub fn is_inside(path: &Path, dir: &Path) -> bool {
    inside(path, dir)
}

/// Whether every commit of `branch` is in `into` (a branch or ref), so deleting the branch loses nothing.
pub fn merged(repo: &Path, branch: &str, into: &str) -> bool {
    git(repo, &["merge-base", "--is-ancestor", &format!("refs/heads/{branch}"), into]).is_ok()
}

/// The repository's remotes: (name, fetch URL).
pub fn remotes(repo: &Path) -> Result<Vec<(String, String)>, AgentError> {
    let mut out = vec![];
    for line in git(repo, &["remote", "-v"])?.lines() {
        let mut parts = line.split_whitespace();
        if let (Some(name), Some(url), Some("(fetch)")) = (parts.next(), parts.next(), parts.next()) {
            out.push((name.to_string(), url.to_string()));
        }
    }
    Ok(out)
}

/// The URLs of the repository's remotes as written in its git config (`remote.<name>.url`), before any rewrite:
/// (name, URL).
pub fn remote_urls(repo: &Path) -> Vec<(String, String)> {
    config_matching(repo, r"^remote\..*\.url$").into_iter()
        .filter_map(|(key, url)| Some((key.strip_prefix("remote.")?.strip_suffix(".url")?.to_string(), url)))
        .collect()
}

/// The starts of the addresses your own git config rewrites (`url.<base>.insteadOf` and `url.<base>.pushInsteadOf`), in
/// every config file the repository reads.
pub fn own_rewrites(repo: &Path) -> Vec<String> {
    config_matching(repo, r"^url\..*\.(insteadof|pushinsteadof)$").into_iter().map(|(_, start)| start).collect()
}

/// Every git setting of the repository whose key matches `pattern`, as written: (key, value). Not the GIT_CONFIG_COUNT
/// settings of Gizai's own environment: a run's own take their place (`connection::git_env`).
fn config_matching(repo: &Path, pattern: &str) -> Vec<(String, String)> {
    let out = git_command(repo).args(["config", "-z", "--get-regexp", pattern]).env_remove("GIT_CONFIG_COUNT").output();
    // git says nothing (exit code 1) when no setting matches
    match out {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).split('\0')
            .filter_map(|entry| entry.split_once('\n')).map(|(k, v)| (k.to_string(), v.to_string())).collect(),
        _ => vec![],
    }
}

/// The ref `fetch_start` fetches `branch` into: `refs/remotes/<remote>/<branch>` through the repository's remote, else
/// a ref git's branch list doesn't show (`refs/gizai/base/<branch>`).
pub fn start_ref(remote: Option<&str>, branch: &str) -> String {
    match remote {
        Some(r) => format!("refs/remotes/{r}/{branch}"),
        None => format!("refs/gizai/base/{branch}"),
    }
}

/// GA-318 (CWE-88): an address (a remote's name, or a project's link) git would read as an option: one that starts with
/// "-". Gizai never starts git with one (this says why, in words for after "Couldn't …: "), and puts `--end-of-options`
/// before every address it gives git, so that git reads it as an address whatever it is.
fn option_refusal(to: &str) -> Option<String> {
    to.starts_with('-').then(|| format!("{to} starts with \"-\", which git reads as an option"))
}

/// Fetches `branch` of the project's repository and returns the ref to start from (`start_ref`): through `remote` when
/// the repository has one for it, else from `url`. Never asks for a password, and gives up after `limit`. An address on
/// Bitbucket's old SSH host goes to its new one (`fetch_config`). An address that starts with "-" is refused before git
/// starts (`option_refusal`).
pub fn fetch_start(repo: &Path, remote: Option<&str>, url: &str, branch: &str, limit: Duration) -> Result<String, AgentError> {
    let from = remote.unwrap_or(url);
    if let Some(why) = option_refusal(from) {
        return Err(AgentError::Git(format!("Couldn't fetch {branch}: {why}")));
    }
    let start = start_ref(remote, branch);
    let spec = format!("+refs/heads/{branch}:{start}");
    let config = fetch_config(repo, from);
    let mut last = String::new();
    // a run starting at the same moment may hold the ref's lock: one retry. Not after no answer at all: a second try
    // would only wait as long again
    for attempt in 0..2 {
        match quiet(repo, &config, &["fetch", "--quiet", "--no-tags", "--end-of-options", from, &spec], limit) {
            Ok(_) => return Ok(start),
            Err(e @ Failure::NoAnswer(_)) => {
                last = e.last_line();
                break;
            }
            Err(e) => last = e.last_line(),
        }
        if attempt == 0 { std::thread::sleep(Duration::from_millis(500)); }
    }
    Err(AgentError::Git(format!("Couldn't fetch {branch} from {from}: {last}")))
}

/// The branch the remote `remote`'s HEAD points to (its default branch), asked over the network: never asks for a
/// password, and gives up after `limit`. None when it has none (an empty repository). An error is git's last line.
/// Bitbucket's old SSH host is asked at its new one (`fetch_config`).
pub fn remote_head(repo: &Path, remote: &str, limit: Duration) -> Result<Option<String>, String> {
    if let Some(why) = option_refusal(remote) {
        return Err(why);
    }
    let args = ["ls-remote", "--symref", "--end-of-options", remote, "HEAD"];
    let out = quiet(repo, &fetch_config(repo, remote), &args, limit).map_err(Failure::last_line)?;
    // ref: refs/heads/main<TAB>HEAD
    Ok(out.lines().find_map(|l| l.strip_prefix("ref: refs/heads/")?.strip_suffix("\tHEAD")).map(str::to_string))
}

/// The `-c` settings for one fetch (or `ls-remote`) of Gizai's from `from` (a remote's name, or an address) in `repo`:
/// an address on Bitbucket's old SSH host (git@bitbucket.org:, ssh://git@bitbucket.org/), as the remote is written or as
/// `from` is, goes to its new one (git@ssh.bitbucket.org:), unless a rewrite of your own decides where it goes
/// (`connection::fetch_config`). Nothing for any other address: your own rewrites alone decide, as for your own fetch.
pub fn fetch_config(repo: &Path, from: &str) -> Vec<String> {
    let mut addresses = vec![from.to_string()];
    addresses.extend(config_values(repo, &format!("remote.{from}.url")));
    // your own rewrites are read only when there is something to rewrite
    if !addresses.iter().any(|a| connection::bitbucket_ssh_address(a).is_some()) {
        return vec![];
    }
    connection::fetch_config(&addresses, &own_rewrites(repo))
}

/// Every value of the git setting `key` in `repo` (`git config --get-all`), as written; none when it isn't set.
fn config_values(repo: &Path, key: &str) -> Vec<String> {
    git(repo, &["config", "--get-all", key]).unwrap_or_default().lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect()
}

/// How many commits `start` has that the checkout in `dir` doesn't.
pub fn behind(dir: &Path, start: &str) -> Result<u32, AgentError> {
    git(dir, &["rev-list", "--count", &format!("HEAD..{start}")])?.trim().parse().map_err(|_| AgentError::Git("rev-list gave no count".into()))
}

pub fn rev_parse(dir: &Path, rev: &str) -> Result<String, AgentError> {
    git(dir, &["rev-parse", "--verify", "--quiet", rev])
}

/// A commit: its id and the first line of its message.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Commit {
    pub sha: String,
    pub subject: String,
}

/// The commits after `base` up to `head` (two commit ids), oldest first, as a pull request lists them. Only the
/// branch's own line counts (first parents): merging main in is one commit, not all of main's.
pub fn commits(dir: &Path, base: &str, head: &str) -> Result<Vec<Commit>, AgentError> {
    for id in [base, head] {
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(AgentError::Git(format!("{id:?} is not a commit id")));
        }
    }
    let out = git(dir, &["log", "--first-parent", "--reverse", "--format=%H%x1f%s", &format!("{base}..{head}")])?;
    Ok(out.lines().filter_map(|l| l.split_once('\x1f'))
        .map(|(sha, subject)| Commit { sha: sha.to_string(), subject: subject.to_string() }).collect())
}

/// The files git tracks in `dir`, relative to it, with `/`: what Docs → Reference reads. Ignored and untracked files
/// aren't among them.
pub fn tracked_files(dir: &Path) -> Result<Vec<String>, AgentError> {
    let out = git(dir, &["-c", "core.quotepath=off", "ls-files", "-z"])?;
    Ok(out.split('\0').filter(|p| !p.is_empty()).map(str::to_string).collect())
}

/// The newest `limit` commits of `rev` along first parents, each with the files it changed against its first parent,
/// as git prints them: per commit a line `\x1e<short id>\x1f<author date, ISO>\x1f<author>\x1f<subject>`, then
/// `<status>\t<path>` lines (`R100\t<old>\t<new>` for a rename). The docs page's commit list
/// (`gizai_docs::index::history` reads it).
pub fn log_name_status(dir: &Path, rev: &str, limit: usize) -> Result<String, AgentError> {
    if rev.is_empty() || rev.starts_with('-') {
        return Err(AgentError::Git(format!("{rev:?} is not a branch or a commit")));
    }
    git(dir, &["-c", "core.quotepath=off", "log", "--first-parent", "-m", "--name-status", &format!("--max-count={limit}"),
        "--format=%x1e%h%x1f%aI%x1f%an%x1f%s", rev, "--"])
}

/// One commit's changes against its first parent, as `git show -p` prints them (`gizai_docs::index::patches` reads it).
/// The Docs page shows them for any commit of a client's repository, so git starts no program of that repository's
/// (GA-362), as `changes::PLAIN` does: no external diff (`--no-ext-diff`), no text conversion (`--no-textconv`: a
/// textconv driver in the repository's git config never runs when a commit is opened), and no look inside a submodule
/// (`IGNORE_SUBMODULES`).
pub fn show_patch(dir: &Path, commit: &str) -> Result<String, AgentError> {
    if commit.len() < 4 || commit.len() > 40 || !commit.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(AgentError::Git(format!("{commit:?} isn't a commit id")));
    }
    git(dir, &["-c", "core.quotepath=off", "show", "--first-parent", "-m", "--no-color", "--no-ext-diff", "--no-textconv",
        IGNORE_SUBMODULES, "--unified=3", "--format=", commit, "--"])
}

/// How long a push may take.
const PUSH_LIMIT: Duration = Duration::from_secs(120);

/// Pushes the local `branch` to the branch of the same name at `to` (a remote's name, or a URL) over SSH with your
/// keys, the default (see `push_branch_over`).
pub fn push_branch(repo: &Path, to: &str, branch: &str) -> Result<(), AgentError> {
    push_branch_over(repo, to, branch, &PushOver::Ssh)
}

/// Pushes the local `branch` to the branch of the same name at `to` (a remote's name, or a URL): over SSH with your
/// keys, or over HTTPS with gh's login, or to Bitbucket over SSH (`over`, set for this one command: no git config or
/// remote changes). Never forces and never asks for anything; gives up after two minutes. A failure says what to
/// check, in plain words.
pub fn push_branch_over(repo: &Path, to: &str, branch: &str, over: &PushOver) -> Result<(), AgentError> {
    if let Some(why) = option_refusal(to) {
        return Err(AgentError::Git(format!("Couldn't push {branch}: {why}")));
    }
    let spec = format!("refs/heads/{branch}:refs/heads/{branch}");
    quiet(repo, &push_config(repo, to, over), &["push", "--quiet", "--end-of-options", to, &spec], PUSH_LIMIT)
        .map(|_| ())
        .map_err(|e| AgentError::Git(format!("Couldn't push {branch} to {to}: {}", e.problem(over))))
}

/// HT-111: makes the branch `branch` at `to` (a remote's name, or a URL) at the commit `rev` of this repository: a batch's
/// feature branch, from the project's main branch as just fetched. Refused when `to` has that branch already (asked first, the
/// way the push goes: `ls_remote`). Never forces and never asks for anything; gives up after two minutes.
pub fn push_new_branch(repo: &Path, to: &str, rev: &str, branch: &str, over: &PushOver) -> Result<(), AgentError> {
    if let Some(why) = option_refusal(to) {
        return Err(AgentError::Git(format!("Couldn't push {branch}: {why}")));
    }
    let head = format!("refs/heads/{branch}");
    if ls_remote(repo, to, std::slice::from_ref(&head), over, PUSH_LIMIT)?.iter().any(|(r, _)| *r == head) {
        return Err(AgentError::Git(format!("{branch} is on {to} already")));
    }
    let sha = rev_parse(repo, &format!("{rev}^{{commit}}")).map_err(|_| AgentError::Git(format!("Couldn't push {branch}: {rev} isn't in {}", repo.display())))?;
    let spec = format!("{sha}:{head}");
    quiet(repo, &push_config(repo, to, over), &["push", "--quiet", "--end-of-options", to, &spec], PUSH_LIMIT)
        .map(|_| ())
        .map_err(|e| AgentError::Git(format!("Couldn't push {branch} to {to}: {}", e.problem(over))))
}

/// What `push_new_commits` did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pushed {
    /// Nothing went: the branch has no commits of its own, or `to` has all of them already.
    Nothing,
    /// The branch went to `to` with this many commits `to` didn't have.
    Commits(u32),
}

/// Gizai's push after a run: pushes the local `branch` to the branch of the same name at `to` (a remote's name, or a
/// URL) with `push_branch_over` (never forced, never asking, plain words when it fails), but only when it has commits
/// `to` doesn't have. `base` is the main branch it started from as last fetched (`start_ref`): `to` has those commits, so
/// a branch without commits of its own goes nowhere. It asks `to` for its copy of the branch first (`ls-remote`, the
/// same way the push goes); when that copy has commits this repository hasn't seen, the push itself says whether it can
/// go, and it can't: it never forces.
pub fn push_new_commits(repo: &Path, to: &str, branch: &str, base: &str, over: &PushOver) -> Result<Pushed, AgentError> {
    if let Some(why) = option_refusal(to) {
        return Err(AgentError::Git(format!("Couldn't push {branch}: {why}")));
    }
    let ours = rev_parse(repo, &format!("refs/heads/{branch}"))
        .map_err(|_| AgentError::Git(format!("Couldn't push {branch}: it isn't in {} any more", repo.display())))?;
    // what `to` has for sure; without the base (gone since it was fetched) every commit counts
    let mut theirs: Vec<String> = rev_parse(repo, &format!("{base}^{{commit}}")).into_iter().collect();
    if new_commits(repo, &ours, &theirs)? == 0 {
        return Ok(Pushed::Nothing);
    }
    let head = format!("refs/heads/{branch}");
    let listed = quiet(repo, &push_config(repo, to, over), &["ls-remote", "--quiet", "--end-of-options", to, &head], PUSH_LIMIT)
        .map_err(|e| AgentError::Git(format!("Couldn't push {branch} to {to}: {}", e.problem(over))))?;
    let copy = listed.lines().filter_map(|l| l.split_once('\t')).find(|(_, r)| r.trim() == head).map(|(sha, _)| sha.trim().to_string());
    match copy {
        Some(sha) if sha == ours => return Ok(Pushed::Nothing),
        // a commit this repository has: what `to` has since
        Some(sha) if sha.chars().all(|c| c.is_ascii_hexdigit()) && git(repo, &["cat-file", "-e", &format!("{sha}^{{commit}}")]).is_ok() => {
            theirs.push(sha)
        }
        // none yet, or one with commits Gizai hasn't seen (the push is refused then)
        _ => {}
    }
    match new_commits(repo, &ours, &theirs)? {
        0 => Ok(Pushed::Nothing),
        n => push_branch_over(repo, to, branch, over).map(|_| Pushed::Commits(n)),
    }
}

/// What `to` (a remote's name, or a URL) has at `refs` (refs, or patterns like `refs/pull/*/head`, as `git ls-remote`
/// takes them): (ref, commit id) pairs, in ref order. It asks the way a push to `to` goes (`over`, as `push_new_commits`
/// does), so a private repository answers too; it never asks for anything, and gives up after `limit`. git's own traffic
/// doesn't count against GitHub's API limit.
pub fn ls_remote(repo: &Path, to: &str, refs: &[String], over: &PushOver, limit: Duration) -> Result<Vec<(String, String)>, AgentError> {
    if let Some(why) = option_refusal(to) {
        return Err(AgentError::Git(format!("Couldn't ask the repository for its branches: {why}")));
    }
    let mut args = vec!["ls-remote", "--quiet", "--end-of-options", to];
    args.extend(refs.iter().map(String::as_str));
    let listed = quiet(repo, &push_config(repo, to, over), &args, limit)
        .map_err(|e| AgentError::Git(format!("Couldn't ask {to} for its branches: {}", e.problem(over))))?;
    let mut out: Vec<(String, String)> = listed.lines().filter_map(|l| l.split_once('\t'))
        .map(|(sha, r)| (r.trim().to_string(), sha.trim().to_string())).collect();
    out.sort();
    Ok(out)
}

/// Whether commit `ancestor` is commit `of` or comes before it (`git merge-base --is-ancestor`). None when this
/// repository doesn't have `of`, so git can't tell.
pub fn is_ancestor(repo: &Path, ancestor: &str, of: &str) -> Option<bool> {
    let id = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_hexdigit());
    if !id(ancestor) || !id(of) || git(repo, &["cat-file", "-e", &format!("{of}^{{commit}}")]).is_err() {
        return None;
    }
    Some(git(repo, &["merge-base", "--is-ancestor", ancestor, of]).is_ok())
}

/// How many commits the local `branch` has that neither `base` (the main branch it started from, as last fetched,
/// `start_ref`) nor `pushed` (the remote's copy of the branch as this repository last saw it, such as
/// `refs/remotes/origin/<branch>`, which a push through that remote updates) has: what a push would still send, as far
/// as this computer knows, without asking the remote. A ref that isn't there counts as nothing.
pub fn unpushed(repo: &Path, branch: &str, base: &str, pushed: Option<&str>) -> Result<u32, AgentError> {
    let ours = rev_parse(repo, &format!("refs/heads/{branch}"))
        .map_err(|_| AgentError::Git(format!("{branch} isn't in {} any more", repo.display())))?;
    let theirs: Vec<String> = std::iter::once(base).chain(pushed)
        .filter_map(|r| rev_parse(repo, &format!("{r}^{{commit}}")).ok()).collect();
    new_commits(repo, &ours, &theirs)
}

/// The branch checked out in the checkout at `dir`, if it is on one (not `--short`: that says `heads/<name>` when a tag
/// has the same name).
pub fn branch_of(dir: &Path) -> Option<String> {
    git(dir, &["symbolic-ref", "--quiet", "HEAD"]).ok()?.strip_prefix("refs/heads/").filter(|b| !b.is_empty()).map(String::from)
}

/// Commit…, on a person's card (GA-111): commits every change in the checkout at `dir`, untracked files included
/// (`git add --all`; what git ignores stays out), with `message`, the way `git commit` in a terminal does, but without
/// the repository's hooks (`NO_HOOKS`, GA-263: an agent may have worked in that worktree before); the author is who your
/// git config says. Returns the new commit. Refuses an empty message, a checkout with a nested repository (GA-367) and
/// one with nothing to commit, and says in plain words why git refused.
///
/// GA-350: submodules stay out of the commit, as they stay out of `uncommitted` (`IGNORE_SUBMODULES`): git add --all
/// looks inside every submodule that holds a repository, with that repository's own settings, so they are left out of
/// its pathspec (`add_pathspec`). And git commit only runs with something staged (`staged`): with nothing to commit it
/// prints a git status, which looks inside them too.
///
/// GA-357: refused for a submodule whose folder name isn't valid UTF-8, which git add's pathspec can't leave out:
/// "Hersir doesn't commit there: " and `NOT_UTF8_SUBMODULE`. GA-361: and for one whose folder name git could read two
/// ways, with `TWO_WAY_SUBMODULE`: its path isn't in NFC (`gitlinks`), or git reads git add's pathspec for it as
/// another name (`add_pathspec`). Found in the index before any other git there, so it is said also when no file has
/// changed.
///
/// GA-367: and refused for every checkout with a nested repository (`nested_repositories`: a submodule whose folder
/// has a `.git`, a checked-out one included), with "Hersir doesn't commit there: " and `nested_said`'s words, as the
/// stash refuses one: no git add runs there, as no pathspec can be trusted to leave such a submodule out. A run can
/// write a NUL byte into a gitlink's name in the index: git ls-files (so `gitlinks`, and `add_pathspec`'s check) reads
/// that name up to the NUL, while git add matches its pathspec against all of it. The folder git add looks inside is
/// the one by the name up to the NUL, as git opens it, and that is the folder `nested_repositories` looks at, so no
/// trick with the name gets past this. Said after GA-357's and GA-361's refusals, and also when no file has changed.
/// You commit in such a checkout yourself, in a terminal.
pub fn commit_all(dir: &Path, message: &str) -> Result<Commit, AgentError> {
    let message = message.trim();
    if message.is_empty() {
        return Err(AgentError::Git("Write a commit message first".into()));
    }
    let pathspec = add_pathspec(dir).map_err(|e| name_said("Hersir doesn't commit there", e))?;
    let nested = nested_repositories(dir).map_err(|e| name_said("Hersir doesn't commit there", e))?;
    if !nested.is_empty() {
        return Err(AgentError::Git(format!("Hersir doesn't commit there: it has {}, whose own settings git could run",
                                           nested_said(&nested))));
    }
    if uncommitted(dir)? == 0 {
        return Err(AgentError::Git("There is nothing to commit: no file has changed".into()));
    }
    add_all(dir, &pathspec)?;
    if !staged(dir)? {
        return Err(AgentError::Git("There is nothing to commit: no file has changed".into()));
    }
    let out = git_command(dir).args(["commit", "--quiet", "-m", message])
        .stdin(std::process::Stdio::null()).env("GIT_TERMINAL_PROMPT", "0").output()
        .map_err(|e| AgentError::Git(format!("can't run git: {e}")))?;
    if !out.status.success() {
        let said = format!("{}\n{}", String::from_utf8_lossy(&out.stderr), String::from_utf8_lossy(&out.stdout));
        return Err(AgentError::Git(commit_refusal(said.trim())));
    }
    let sha = git(dir, &["rev-parse", "HEAD"])?;
    let subject = git(dir, &["log", "-1", "--format=%s", "HEAD"])?;
    Ok(Commit { sha, subject })
}

/// git add's pathspec for `add_all` in the checkout at `dir` (its top folder): all of it (`.`) without its submodules
/// (`gitlinks`, GA-350), one `:(exclude,literal)<path>` each. For each one that holds a repository, git add runs a git
/// status inside it, with that repository's own settings, and git add has no option to leave them out. So the changes
/// inside a submodule aren't added, and neither is a new commit of it.
///
/// GA-361: only when git leaves each of them out under the very name the index holds. git reads a path it is given
/// before it matches it: git on macOS turns it into NFC (`core.precomposeunicode`, which git init turns on there), and
/// every git tidies it (`./lib` is `lib`; on Windows `\` is `/`). The index's name needn't be either: a run can write
/// the index file itself. So Hersir asks git: `git ls-files --stage` with the same pathspec reads it as git add does,
/// reads the index alone, and lists what it leaves in. With a submodule among those, git add would look inside that
/// one: the checkout is refused (`TWO_WAY_SUBMODULE`), and no git add runs.
///
/// GA-367: git ls-files doesn't always match as git add does: it reads a name with a NUL byte in it up to the NUL, git
/// add all of it. So Commit… doesn't trust this pathspec with a submodule that holds a repository: it refuses such a
/// checkout (`nested_repositories`). The pathspec leaves out the others, such as a submodule never checked out, so
/// their gitlinks stay as they are.
fn add_pathspec(dir: &Path) -> Result<Vec<String>, AgentError> {
    let links = gitlinks(dir)?;
    let mut pathspec = vec![".".to_string()];
    pathspec.extend(links.iter().map(|p| format!(":(exclude,literal){p}")));
    if !links.is_empty() {
        let left_in = pathspec_git(dir, &["ls-files", "--stage", "-z"], &pathspec)?;
        // "<mode> <id> <stage>\t<path>", as in `gitlinks`
        if left_in.split(|&b| b == 0).any(|entry| entry.starts_with(b"160000 ")) {
            return Err(AgentError::Git(TWO_WAY_SUBMODULE.into()));
        }
    }
    Ok(pathspec)
}

/// `git add --all` in the checkout at `dir` (its top folder), with `pathspec` (`add_pathspec`: without its submodules).
/// A nested repository that git doesn't track yet is added as git does it (a gitlink, from its HEAD alone).
fn add_all(dir: &Path, pathspec: &[String]) -> Result<(), AgentError> {
    pathspec_git(dir, &["add", "--all"], pathspec).map(|_| ())
}

/// git with `args`, then `--` and `pathspec`, in the checkout at `dir` (`command_in`), without input: its output as git
/// wrote it, or what git said when it failed. The pathspecs' magic counts, whatever Hersir itself was started with.
fn pathspec_git(dir: &Path, args: &[&str], pathspec: &[String]) -> Result<Vec<u8>, AgentError> {
    let (mut cmd, refused) = command_in(dir);
    if let Some(why) = refused {
        return Err(AgentError::Git(why));
    }
    for var in ["GIT_LITERAL_PATHSPECS", "GIT_GLOB_PATHSPECS", "GIT_NOGLOB_PATHSPECS", "GIT_ICASE_PATHSPECS"] {
        cmd.env_remove(var);
    }
    let out = cmd.args(args).arg("--").args(pathspec).stdin(std::process::Stdio::null()).output()
        .map_err(|e| AgentError::Git(format!("can't run git: {e}")))?;
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err(AgentError::Git(String::from_utf8_lossy(&out.stderr).trim().to_string()))
    }
}

/// Whether the index of the checkout at `dir` has something to commit, the way git commit decides it: the index against
/// the latest commit (`git diff-index --cached`), a submodule's new commit included. It reads neither the files on disk
/// nor a submodule, so it needs no `IGNORE_SUBMODULES`. True on a branch without a commit yet, where git commit only
/// prints a status (of an index without entries) when nothing is staged.
fn staged(dir: &Path) -> Result<bool, AgentError> {
    if rev_parse(dir, "HEAD").is_err() {
        return Ok(true);
    }
    let (mut cmd, refused) = command_in(dir);
    if let Some(why) = refused {
        return Err(AgentError::Git(why));
    }
    let out = cmd.args(["diff-index", "--cached", "--quiet", "HEAD", "--"]).stdin(std::process::Stdio::null()).output()
        .map_err(|e| AgentError::Git(format!("can't run git: {e}")))?;
    match out.status.code() {
        Some(0) => Ok(false),
        Some(1) => Ok(true),
        _ => Err(AgentError::Git(String::from_utf8_lossy(&out.stderr).trim().to_string())),
    }
}

/// Why `git commit` refused, in plain words where Gizai knows them, else git's last lines.
fn commit_refusal(said: &str) -> String {
    if said.contains("Please tell me who you are") || said.contains("unable to auto-detect email address") {
        return "git doesn't know who you are: set your name and email with git config --global user.name \"Your Name\" and \
                git config --global user.email you@example.com, then commit again".into();
    }
    let lines: Vec<&str> = said.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let tail = lines[lines.len().saturating_sub(5)..].join(" · ");
    if tail.is_empty() { "git couldn't commit".into() } else { format!("git couldn't commit: {tail}") }
}

/// How many commits `ours` has that none of `theirs` has (commit ids).
fn new_commits(repo: &Path, ours: &str, theirs: &[String]) -> Result<u32, AgentError> {
    let mut args = vec!["rev-list", "--count", ours];
    if !theirs.is_empty() {
        args.push("--not");
        args.extend(theirs.iter().map(String::as_str));
    }
    git(repo, &args)?.trim().parse().map_err(|_| AgentError::Git("rev-list gave no count".into()))
}

/// Whether you can push to `to` the way `push_branch_over` would, without pushing anything: a dry run of the
/// repository's latest commit to a new branch. It reaches GitHub (or Bitbucket) and needs write access, but sends
/// nothing and runs no hooks.
pub fn can_push(repo: &Path, to: &str, over: &PushOver, limit: Duration) -> Result<(), Problem> {
    if let Some(why) = option_refusal(to) {
        return Err(Problem::new(format!("Hersir doesn't push to it: {why}"), "Change the project's repository link on its page (Edit)."));
    }
    let args = ["push", "--dry-run", "--quiet", "--no-verify", "--end-of-options", to, "HEAD:refs/heads/hersir-connection-check"];
    quiet(repo, &push_config(repo, to, over), &args, limit).map(|_| ()).map_err(|e| e.problem(over))
}

/// `over`'s settings for one push to `to`: for Bitbucket with the addresses `to` pushes to and the starts your own git
/// config rewrites (`PushOver::git_config_in`), so an address with a user name in it goes over SSH too, and one on
/// Bitbucket's old SSH host goes to its new one unless a rewrite of yours decides.
fn push_config(repo: &Path, to: &str, over: &PushOver) -> Vec<String> {
    match over {
        PushOver::Bitbucket => over.git_config_in(&push_addresses(repo, to), &own_rewrites(repo)),
        _ => over.git_config(),
    }
}

/// The addresses a push to `to` goes to, as written: `to` itself (an address), or the push addresses of the remote it
/// names (`remote.<name>.pushurl`, else its `url`).
fn push_addresses(repo: &Path, to: &str) -> Vec<String> {
    let mut out = vec![to.to_string()];
    for key in ["pushurl", "url"] {
        let found = config_values(repo, &format!("remote.{to}.{key}"));
        if !found.is_empty() {
            out.extend(found);
            break;
        }
    }
    out
}

/// Where a push to `to` (a remote's name, or an address) goes with `over`'s settings, as git itself works it out after
/// every rewrite, yours and Gizai's: the remote's first push address (`git remote get-url --push`, which follows
/// `pushInsteadOf` too), or the address after the `insteadOf` rules (`git ls-remote --get-url`). Nothing is sent. None
/// when git can't say.
pub fn push_url(repo: &Path, to: &str, over: &PushOver) -> Option<String> {
    // (a remote's name and a project's link never start with "-": `option_refusal`)
    if option_refusal(to).is_some() {
        return None;
    }
    let args: Vec<&str> = if remote_urls(repo).iter().any(|(name, _)| name == to) {
        vec!["remote", "get-url", "--push", "--end-of-options", to]
    } else {
        vec!["ls-remote", "--get-url", "--end-of-options", to]
    };
    let out = quiet(repo, &push_config(repo, to, over), &args, Duration::from_secs(10)).ok()?;
    out.lines().map(str::trim).find(|l| !l.is_empty()).map(String::from)
}

/// The remote `name`'s addresses as written in the repository's git config: its URLs (`remote.<name>.url`; it fetches
/// from the first) and its push URLs (`remote.<name>.pushurl`; none: it pushes to its URLs).
pub fn remote_addresses(repo: &Path, name: &str) -> (Vec<String>, Vec<String>) {
    (config_values(repo, &format!("remote.{name}.url")), config_values(repo, &format!("remote.{name}.pushurl")))
}

/// Every branch that is checked out in a worktree of the repository, with that worktree.
pub fn checked_out(repo: &Path) -> Result<std::collections::HashMap<String, PathBuf>, AgentError> {
    Ok(worktrees(repo)?.into_iter().filter_map(|(p, b)| Some((b?, p))).collect())
}

/// The worktree that has `branch` checked out, if one does.
pub fn worktree_of(repo: &Path, branch: &str) -> Result<Option<PathBuf>, AgentError> {
    Ok(worktrees(repo)?.into_iter().find(|(_, b)| b.as_deref() == Some(branch)).map(|(p, _)| p))
}

/// `worktree_of`, when Hersir's git may read that worktree (GA-322): `repo` itself (its main checkout), or the card
/// worktree of `repo` that the folder is in (its top folder, `card_folder`), where Hersir's git takes its git folders
/// from the repository. None for any other folder: git lists a linked worktree where the `gitdir` file in its own folder
/// in the repository's git folder says, and a run may write that file (Codex's sandbox does, for its commits), so the
/// folder could be one of the agent's own, whose git settings start programs. Never the path as git lists it: a link
/// there could point elsewhere by the time git runs. On Windows a plain path (`for_git`), for `git -C`.
pub fn safe_worktree_of(repo: &Path, branch: &str) -> Result<Option<PathBuf>, AgentError> {
    let Some(wt) = worktree_of(repo, branch)? else { return Ok(None) };
    Ok(match card_of(&wt) {
        Some((card, of)) => same(&of, repo).then(|| for_git(&card)),
        None => same(&wt, repo).then(|| repo.to_path_buf()),
    })
}

/// Removes a worktree, never by force: git refuses one with uncommitted changes or untracked files, and says so. Its
/// `.gizai-tmp` goes with it: `info/exclude` makes it ignored, not untracked (`exclude_temp`).
pub fn remove_worktree(repo: &Path, path: &Path) -> Result<(), AgentError> {
    remove_worktree_within(repo, path, None)
}

/// HT-116: `remove_worktree`, with git stopped after `limit` (None: no limit). git deletes a worktree's ignored files
/// without a word, and a big build folder takes a while; one that takes longer than the limit is stopped, so the
/// repository's lock (`one_at_a_time`) is free again for the rest. What git deleted until then stays deleted; the next
/// removal finishes it.
pub fn remove_worktree_within(repo: &Path, path: &Path, limit: Option<Duration>) -> Result<(), AgentError> {
    let args = ["worktree", "remove", &*path.to_string_lossy()].map(String::from);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let Some(limit) = limit else {
        return one_at_a_time(repo, || git(repo, &args)).map(|_| ());
    };
    one_at_a_time(repo, || {
        let (mut cmd, refused) = command_in(repo);
        if let Some(why) = refused {
            return Err(AgentError::Git(why));
        }
        cmd.args(&args);
        match github::run(cmd, None, limit) {
            Ok((true, _, _)) => Ok(()),
            Ok((false, _, err)) => Err(AgentError::Git(err.trim().to_string())),
            Err(e) if e.kind() == std::io::ErrorKind::TimedOut => Err(AgentError::Git(too_long(limit))),
            Err(e) => Err(AgentError::Git(format!("can't run git: {e}"))),
        }
    })
}

/// HT-116: why a removal that took longer than `limit` stopped, in words for after "kept its worktree … (": "it took
/// longer than 5 minutes, so Hersir stopped it".
pub fn too_long(limit: Duration) -> String {
    let secs = limit.as_secs();
    let took = if secs >= 60 && secs % 60 == 0 {
        let m = secs / 60;
        format!("{m} {}", if m == 1 { "minute" } else { "minutes" })
    } else {
        format!("{secs} {}", if secs == 1 { "second" } else { "seconds" })
    };
    format!("it took longer than {took}, so Hersir stopped it")
}

/// HT-116: how many commits the local `branch` has that none of `mains` has (the project's main branch here and as last
/// fetched; a ref that isn't there counts as nothing) and no remote-tracking branch has (`--remotes`: what a push through
/// a remote updates): the commits that exist only on this computer, as far as it knows without asking a remote. An
/// error when the branch isn't there.
pub fn unpushed_anywhere(repo: &Path, branch: &str, mains: &[String]) -> Result<u32, AgentError> {
    let ours = rev_parse(repo, &format!("refs/heads/{branch}"))
        .map_err(|_| AgentError::Git(format!("{branch} isn't in {} any more", repo.display())))?;
    let theirs: Vec<String> = mains.iter().filter_map(|r| rev_parse(repo, &format!("{r}^{{commit}}")).ok()).collect();
    let mut args = vec!["rev-list", "--count", ours.as_str(), "--not", "--remotes"];
    args.extend(theirs.iter().map(String::as_str));
    git(repo, &args)?.trim().parse().map_err(|_| AgentError::Git("git rev-list gave no count".into()))
}

/// Deletes a local branch (git refuses one that is checked out somewhere).
pub fn delete_branch(repo: &Path, branch: &str) -> Result<(), AgentError> {
    git(repo, &["branch", "-D", branch]).map(|_| ())
}

/// What `remove_card_worktree` did with a card's worktree and branch.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Removal {
    /// The worktree it removed.
    pub removed: Option<PathBuf>,
    /// The worktree it left in place, and why: it isn't one of Gizai's, its git folder was changed, or git refused
    /// (uncommitted changes).
    pub kept: Option<(PathBuf, String)>,
    /// Whether it deleted the branch.
    pub branch_deleted: bool,
    /// Why the branch stayed, when it was asked to delete it.
    pub branch_kept: Option<String>,
}

impl Removal {
    /// What it did, as short phrases for one sentence ("removed its worktree", "deleted branch gizai/gz-1-x").
    pub fn phrases(&self, branch: &str) -> Vec<String> {
        let mut out = vec![];
        if self.removed.is_some() {
            out.push("removed its worktree".to_string());
        }
        if let Some((path, why)) = &self.kept {
            out.push(format!("kept its worktree {} ({why})", path.display()));
        }
        if self.branch_deleted {
            out.push(format!("deleted branch {branch}"));
        }
        if let Some(why) = &self.branch_kept {
            out.push(format!("kept branch {branch} ({why})"));
        }
        out
    }
}

/// Removes a card's worktree and, with `delete_branch`, its branch. One function for every clean-up: after a card's
/// pull request is merged, and Settings → Data for the worktrees of finished cards.
/// - The worktree is the one that has `branch` checked out. Only one inside `worktrees_dir` (Gizai's own folder) is
///   removed, and never by force: git keeps one with uncommitted changes or untracked files. HT-168: when nothing but
///   Hersir's scratch (`SCRATCH`) and changes of a file's mode alone are uncommitted, those go first (`tidy`). One whose folder is
///   already gone only leaves git's list. Its runs' temp folder in `temp_base()` goes with it (`remove_run_temp`).
///   One whose git folder a run changed stays (`git_folder_problem`, GA-322): git's check for uncommitted changes there
///   would read its settings from where the run pointed it. So does one with a nested repository
///   (`nested_repositories`, GA-350), whose own settings that check could run: git refuses one itself too, but Hersir
///   doesn't leave that to git. And one with a submodule whose folder name isn't valid UTF-8 (`NOT_UTF8_SUBMODULE`,
///   GA-357), which Hersir can't look for by name, or isn't in NFC (`TWO_WAY_SUBMODULE`, GA-361).
/// - The branch goes only when no worktree has it checked out any more (a kept worktree keeps it). `git branch -D`
///   also deletes commits that aren't merged anywhere, so the caller decides whether that is fine.
pub fn remove_card_worktree(repo: &Path, worktrees_dir: &Path, branch: &str, delete_branch: bool) -> Removal {
    remove_card_worktree_with(repo, worktrees_dir, &temp_base(), branch, delete_branch)
}

/// `remove_card_worktree`, with the runs' temp folders in `temp_base` (Gizai's `AppState::temp_base`; a test's Gizai
/// keeps them in its own folder).
pub fn remove_card_worktree_with(repo: &Path, worktrees_dir: &Path, temp_base: &Path, branch: &str, delete_branch: bool) -> Removal {
    remove_card_worktree_within(repo, worktrees_dir, temp_base, branch, delete_branch, None)
}

/// HT-116: `remove_card_worktree_with`, with git's removal of the worktree stopped after `limit` (`remove_worktree_within`):
/// then the worktree is kept with why (`too_long`), and so is its branch.
pub fn remove_card_worktree_within(repo: &Path, worktrees_dir: &Path, temp_base: &Path, branch: &str, delete_branch: bool,
                                   limit: Option<Duration>) -> Removal {
    let mut out = Removal::default();
    let checked_out = match worktree_of(repo, branch) {
        Ok(None) => false,
        Ok(Some(wt)) if !inside(&wt, worktrees_dir) => {
            out.kept = Some((wt, "it isn't one of Hersir's worktrees".into()));
            true
        }
        // GA-322: git's own look for uncommitted changes before it removes one (a git status in it) follows the worktree's
        // .git file and its git folder's commondir, which a run may have changed (`git_folder_problem`)
        Ok(Some(wt)) if wt.exists() && git_folder_problem(repo, &wt).is_some() => {
            out.kept = Some((wt, "its git folder was changed, so Hersir doesn't run git there".into()));
            true
        }
        // GA-350: and one with a nested repository, whose own settings that git status could run
        Ok(Some(wt)) => match wt.exists().then(|| nested_refusal(&wt)).flatten() {
            Some(why) => {
                out.kept = Some((wt, why));
                true
            }
            None => {
                // named from the worktree's path as it is on disk, so before the worktree goes; also what a Hersir from
                // before GA-434 left in its temp folder (`older_temp_base`)
                let temp = run_temp_in(temp_base, &wt);
                let older = older_temp_base(temp_base).map(|base| (run_temp_in(&base, &wt), base));
                // HT-168: with nothing but Hersir's scratch and changes of a file's mode alone uncommitted, those go first, so
                // git's own check finds the worktree clean; with work there it stays as it is, and git keeps it
                if wt.exists() {
                    let _ = tidy(&wt);
                }
                match remove_worktree_within(repo, &wt, limit) {
                    Ok(()) => {
                        // only throwaway files: one that can't go doesn't undo the worktree's removal
                        let _ = remove_from_base(temp_base, &temp);
                        if let Some((temp, base)) = &older {
                            let _ = remove_from_base(base, temp);
                        }
                        out.removed = Some(wt);
                        false
                    }
                    Err(e) => {
                        out.kept = Some((wt, refusal(e)));
                        true
                    }
                }
            }
        },
        Err(e) => {
            if delete_branch {
                out.branch_kept = Some(refusal(e));
            }
            return out;
        }
    };
    // a kept worktree keeps its branch (and `kept` says why)
    if delete_branch && !checked_out {
        match self::delete_branch(repo, branch) {
            Ok(()) => out.branch_deleted = true,
            Err(e) => out.branch_kept = Some(refusal(e)),
        }
    }
    out
}

/// GA-350: why `remove_card_worktree` keeps the worktree `wt` (its top folder) for its nested repositories
/// (`nested_repositories`), in words for after "kept its worktree …"; None when it has none. When git can't list them,
/// the worktree stays too, with git's reason; with a submodule whose folder name isn't valid UTF-8 (GA-357) that is
/// `NOT_UTF8_SUBMODULE`, as is, and with one whose name isn't in NFC (GA-361) `TWO_WAY_SUBMODULE`.
fn nested_refusal(wt: &Path) -> Option<String> {
    match nested_repositories(wt) {
        Ok(found) if found.is_empty() => None,
        Ok(found) => Some(format!("it has {}, whose own settings git could run", nested_said(&found))),
        Err(e) => Some(refusal(e)),
    }
}

/// git's reason, in plain words where Gizai knows them.
fn refusal(e: AgentError) -> String {
    let msg = match e {
        AgentError::Git(m) => m,
        other => other.to_string(),
    };
    if msg.contains("modified or untracked files") {
        return "it has uncommitted changes".into();
    }
    let msg = msg.lines().last().unwrap_or("git failed").trim();
    msg.strip_prefix("fatal: ").or_else(|| msg.strip_prefix("error: ")).unwrap_or(msg).to_string()
}

/// Whether `path` is inside `dir`, as they are on disk. A folder that is gone counts by the nearest folder above it
/// that is still there.
fn inside(path: &Path, dir: &Path) -> bool {
    let Ok(dir) = dir.canonicalize() else { return false };
    let Some(real) = on_disk(path) else { return false };
    real != dir && real.starts_with(&dir)
}

/// `path` as it is on disk: the nearest folder of it that is there with its links resolved, and the rest as written, so
/// a folder that is gone has the path it had. None when no part of it is there.
fn on_disk(path: &Path) -> Option<PathBuf> {
    let (mut here, mut rest) = (path.to_path_buf(), vec![]);
    while !here.exists() {
        match (here.file_name(), here.parent()) {
            (Some(name), Some(up)) => {
                rest.push(name.to_os_string());
                here = up.to_path_buf();
            }
            _ => return None,
        }
    }
    let mut real = here.canonicalize().ok()?;
    for name in rest.into_iter().rev() {
        real.push(name);
    }
    Some(real)
}

/// How many files in the checkout at `dir` have uncommitted changes (untracked ones included). Submodules are left out
/// (`IGNORE_SUBMODULES`): git never looks inside one.
pub fn uncommitted(dir: &Path) -> Result<usize, AgentError> {
    Ok(git(dir, &["status", "--porcelain", IGNORE_SUBMODULES])?.lines().filter(|l| !l.trim().is_empty()).count())
}

/// GA-357: `gitlinks`' refusal of a checkout with a submodule whose folder name isn't valid UTF-8, word for word. Each
/// place that leaves such a checkout alone says it, after its own words as for a nested repository (`name_said`):
/// Commit…, the stash of Remove anyway, the worktree's removal and its take-over by a new card.
pub const NOT_UTF8_SUBMODULE: &str = "it has a submodule whose folder name isn't valid UTF-8, whose own settings git could run";

/// GA-361: the refusal of a checkout with a submodule whose folder name git could read two ways, word for word, said
/// as `NOT_UTF8_SUBMODULE` is: by `gitlinks` when the name isn't in NFC, so by the same four places, and by Commit…
/// when git reads git add's pathspec for it as another name (`add_pathspec`).
pub const TWO_WAY_SUBMODULE: &str = "it has a submodule whose folder name git could read two ways, whose own settings git could run";

/// The submodules in the index of the checkout at `dir` (gitlinks: a real submodule, or a nested repository a run
/// committed), relative to `dir`, in the index's order. From the index alone (`git ls-files --stage`), so git never looks
/// inside one for this.
///
/// GA-357: read as git's bytes, not as text, and refused (`NOT_UTF8_SUBMODULE`) when a gitlink's path isn't valid UTF-8,
/// which a folder name on Linux needn't be. As text such a name changes, so `nested_repositories` wouldn't find its `.git`
/// and `add_pathspec` wouldn't leave it out, and git would look inside it with its own settings. It is refused
/// whether its folder is there or not. Such a name on any other entry, such as a file's, doesn't matter here.
///
/// GA-361: refused too (`TWO_WAY_SUBMODULE`) when a gitlink's path isn't in NFC, Unicode's composed form, such as
/// `cafe` and U+0301 for `café`. git on macOS turns a path it is given into NFC, so it would read `add_pathspec`'s
/// exclusion of that gitlink as one of `café` and look inside it after all: macOS finds the folder under either name.
/// On every system, as GA-357's refusal; a file with such a name doesn't matter here either.
pub fn gitlinks(dir: &Path) -> Result<Vec<String>, AgentError> {
    let index = git_bytes(dir, &["ls-files", "--stage", "-z"])?;
    let nfc = icu_normalizer::ComposingNormalizerBorrowed::new_nfc();
    let mut links: Vec<String> = vec![];
    for entry in index.split(|&b| b == 0) {
        // "<mode> <id> <stage>\t<path>"
        let Some(tab) = entry.iter().position(|&b| b == b'\t') else { continue };
        let (info, path) = (&entry[..tab], &entry[tab + 1..]);
        if !info.starts_with(b"160000 ") || path.is_empty() {
            continue;
        }
        let path = std::str::from_utf8(path).map_err(|_| AgentError::Git(NOT_UTF8_SUBMODULE.into()))?;
        if !nfc.is_normalized(path) {
            return Err(AgentError::Git(TWO_WAY_SUBMODULE.into()));
        }
        links.push(path.to_string());
    }
    // a merge conflict lists a path once per side
    links.dedup();
    Ok(links)
}

/// `e` with `before` in front, the way GA-350's refusal starts at that place, when it is a refusal of a submodule for
/// its folder name: `NOT_UTF8_SUBMODULE` (GA-357) or `TWO_WAY_SUBMODULE` (GA-361); any other error as it is.
fn name_said(before: &str, e: AgentError) -> AgentError {
    match e {
        AgentError::Git(m) if m == NOT_UTF8_SUBMODULE || m == TWO_WAY_SUBMODULE => AgentError::Git(format!("{before}: {m}")),
        other => other,
    }
}

/// GA-350: the submodules of the checkout at `dir` (`gitlinks`; `dir` is its top folder) that hold a repository now: a
/// `.git` in their folder, whatever it is (a folder, a file or a link). git looks inside each of those, with that
/// repository's own settings, when it checks the checkout for changes, and git add --all and git stash can't leave
/// submodules out (`IGNORE_SUBMODULES`), so Hersir doesn't run them there. Nor git worktree remove or move: its check
/// for uncommitted changes is a git status there, and git refuses such a worktree before it today ("working trees
/// containing submodules cannot be moved or removed"), but Hersir doesn't leave that to git. Found without git in
/// them: their own settings could start programs, such as a clean filter. A submodule whose folder name isn't valid
/// UTF-8 or isn't in NFC is `gitlinks`' error (`NOT_UTF8_SUBMODULE`, GA-357; `TWO_WAY_SUBMODULE`, GA-361), so each of
/// those places refuses the checkout for it too.
///
/// GA-367: Commit… (`commit_all`) refuses such a checkout as well. The folder looked at is the one git looks inside: a
/// gitlink's name as git ls-files gives it, which is how git opens its folder also when a run wrote a NUL byte into
/// the name in the index (git ls-files and git open it by the name up to the NUL).
pub fn nested_repositories(dir: &Path) -> Result<Vec<String>, AgentError> {
    Ok(gitlinks(dir)?.into_iter().filter(|p| std::fs::symlink_metadata(dir.join(p).join(".git")).is_ok()).collect())
}

/// "a nested repository in vendor/lib", or "nested repositories in vendor/lib and 2 more", for the sentences that say
/// why Hersir leaves a checkout alone (`nested_repositories`).
fn nested_said(paths: &[String]) -> String {
    match paths {
        [] => "no nested repository".into(),
        [one] => format!("a nested repository in {one}"),
        [first, rest @ ..] => format!("nested repositories in {first} and {} more", rest.len()),
    }
}

/// What a file's uncommitted change is, from its two letters in `git status --porcelain`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FileChangeKind {
    /// Untracked, or added to the index.
    New,
    /// Modified, renamed, copied, a type change or a merge conflict.
    Changed,
    Deleted,
}

/// A file with an uncommitted change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UncommittedFile {
    /// Relative to the checkout; a renamed file's new path. An untracked folder is one entry, ending in `/`.
    pub path: String,
    pub change: FileChangeKind,
}

/// The files in the checkout at `dir` with uncommitted changes, untracked ones included, in git status's order: one per
/// line of `git status --porcelain`, so as many as `uncommitted` counts. Submodules are left out (`IGNORE_SUBMODULES`).
pub fn uncommitted_files(dir: &Path) -> Result<Vec<UncommittedFile>, AgentError> {
    Ok(parse_status(&git(dir, &["status", "--porcelain", "-z", IGNORE_SUBMODULES])?))
}

/// The files of `git status --porcelain -z` output: "XY path", each followed by a NUL, and after a rename or copy its
/// old path as one more field.
pub fn parse_status(out: &str) -> Vec<UncommittedFile> {
    status_entries(out).into_iter().map(|(_, f)| f).collect()
}

/// `parse_status`, each file with whether it is untracked ("??"), not added.
fn status_entries(out: &str) -> Vec<(bool, UncommittedFile)> {
    let mut files = vec![];
    let mut fields = out.split('\0');
    while let Some(entry) = fields.next() {
        let (Some(xy), Some(path)) = (entry.get(..2), entry.get(3..)) else { continue };
        if path.is_empty() {
            continue;
        }
        if xy.contains(['R', 'C']) {
            fields.next();
        }
        let change = match xy {
            "??" => FileChangeKind::New,
            _ if xy.contains('A') => FileChangeKind::New,
            _ if xy.contains('D') => FileChangeKind::Deleted,
            _ => FileChangeKind::Changed,
        };
        files.push((xy == "??", UncommittedFile { path: path.to_string(), change }));
    }
    files
}

/// HT-168: Hersir's scratch patterns, the one list: names Hersir's own agents give their temporary output (test logs,
/// JSON reports, screenshots, build caches). An untracked file or folder that matches one doesn't keep a worktree
/// (`work_files`), and goes with it (`tidy`). Read as a .gitignore line without a slash in the middle: it matches a
/// file's or folder's name at any depth, one that ends in `/` only a folder's, and `*` stands for any characters.
/// - `.qa-*`: QA's test output and reports (`.qa-full-suite-1.txt`, `.qa-fix10.json`, `.qa-shots/`);
/// - `.gizai-tmp*`: files a run named after its temp folder (`.gizai-tmp-run1.txt`, `.gizai-tmp-suite.txt`), and that
///   folder itself;
/// - `qa-screenshots-*/` and `.qa-shots/`: screenshot folders (`qa-screenshots-APPI-8/`);
/// - `*.tsbuildinfo`: TypeScript's build cache (`tsconfig.tsbuildinfo`);
/// - `.playwright-mcp/`: the folder the Playwright MCP server saves an agent's screenshots and logs in.
pub const SCRATCH: [&str; 6] = [".qa-*", ".gizai-tmp*", "qa-screenshots-*/", ".qa-shots/", "*.tsbuildinfo", ".playwright-mcp/"];

/// HT-168: whether the untracked `path` (relative to the checkout, a folder ending in `/`, as git status gives it) is
/// Hersir's scratch: it, or a folder it is in, matches a pattern of `SCRATCH`.
pub fn is_scratch(path: &str) -> bool {
    let folder = path.ends_with('/');
    let names: Vec<&str> = path.split('/').filter(|n| !n.is_empty()).collect();
    names.iter().enumerate().any(|(i, name)| {
        let is_folder = folder || i + 1 < names.len();
        SCRATCH.iter().any(|p| match p.strip_suffix('/') {
            Some(p) => is_folder && wildcard(p, name),
            None => wildcard(p, name),
        })
    })
}

/// Whether `name` matches `pattern`, where `*` stands for any characters (none included) and the rest is as written.
fn wildcard(pattern: &str, name: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or("");
    let Some(mut rest) = name.strip_prefix(first) else { return false };
    let parts: Vec<&str> = parts.collect();
    let Some((last, middle)) = parts.split_last() else { return rest.is_empty() };
    for part in middle {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.len() >= last.len() && rest.ends_with(last)
}

/// HT-168: a checkout's uncommitted changes, sorted for the keep rules (`work_files`, `tidy`).
#[derive(Debug, Clone, Default, PartialEq)]
struct Sorted {
    /// What keeps the checkout: every change `git -c core.fileMode=false status` sees, but untracked scratch.
    work: Vec<UncommittedFile>,
    /// Untracked scratch to delete, relative to the checkout: a file or folder that matches `SCRATCH`, and the files of an
    /// untracked folder of other files whose names match (all of them, or with some work beside them).
    scratch: Vec<String>,
}

/// HT-168: the files whose uncommitted changes keep the checkout at `dir`: the one rule for the keep rules of every
/// removal (Hersir's own, Remove all finished, the cap's, after a merge), the take-over by a new card and Settings →
/// Data's list. It leaves out what isn't work:
/// - a tracked file whose mode alone changed (100755 → 100644): git status as `git -c core.fileMode=false status` sees it;
/// - an untracked file or folder that is Hersir's scratch (`SCRATCH`), and an untracked folder whose files all are;
/// - ignored files, as git status does.
///
/// Every other change keeps it: a modified, deleted or renamed tracked file, a staged change (a staged change of mode
/// too), any other untracked file. In git status's order, an untracked folder as one entry ending in `/`; submodules
/// left out (`IGNORE_SUBMODULES`).
pub fn work_files(dir: &Path) -> Result<Vec<UncommittedFile>, AgentError> {
    Ok(sort_changes(dir)?.work)
}

/// `work_files`, with the scratch beside the work.
fn sort_changes(dir: &Path) -> Result<Sorted, AgentError> {
    let out = git(dir, &["-c", "core.fileMode=false", "status", "--porcelain", "-z", "--untracked-files=normal", IGNORE_SUBMODULES])?;
    let mut sorted = Sorted::default();
    for (untracked, file) in status_entries(&out) {
        if !untracked {
            sorted.work.push(file);
        } else if is_scratch(&file.path) {
            sorted.scratch.push(file.path);
        } else if file.path.ends_with('/') {
            // git shows a folder of untracked files as one entry: it is scratch when each file in it is
            let inside = untracked_in(dir, &file.path)?;
            let (scratch, work): (Vec<String>, Vec<String>) = inside.into_iter().partition(|p| is_scratch(p));
            sorted.scratch.extend(scratch);
            if !work.is_empty() {
                sorted.work.push(file);
            }
        } else {
            sorted.work.push(file);
        }
    }
    Ok(sorted)
}

/// The untracked files (not ignored ones) in the untracked folder `folder` of the checkout at `dir`, relative to the
/// checkout; a nested repository there as its folder, ending in `/`, as git lists it without looking inside.
fn untracked_in(dir: &Path, folder: &str) -> Result<Vec<String>, AgentError> {
    let out = git(dir, &["--literal-pathspecs", "ls-files", "--others", "--exclude-standard", "-z", "--", folder])?;
    Ok(out.split('\0').filter(|p| !p.is_empty()).map(str::to_string).collect())
}

/// HT-168: the tracked files of the checkout at `dir` whose mode alone changed (100755 → 100644, content the same): what
/// git status shows changed and `git -c core.fileMode=false status` doesn't. None on a system or in a repository where
/// git doesn't look at modes (Windows, `core.fileMode` false).
fn mode_only(dir: &Path) -> Result<Vec<String>, AgentError> {
    let tracked = |out: &str| status_entries(out).into_iter().filter(|(untracked, _)| !untracked).map(|(_, f)| f.path);
    let with_modes = git(dir, &["status", "--porcelain", "-z", "--untracked-files=no", IGNORE_SUBMODULES])?;
    let without = git(dir, &["-c", "core.fileMode=false", "status", "--porcelain", "-z", "--untracked-files=no", IGNORE_SUBMODULES])?;
    let without: std::collections::HashSet<String> = tracked(&without).collect();
    Ok(tracked(&with_modes).filter(|p| !without.contains(p)).collect())
}

/// HT-168: makes the checkout at `dir` clean for git when only what isn't work is uncommitted there (`work_files` is
/// empty): it deletes the untracked scratch (`SCRATCH`; never through a link, and a folder emptied by it goes too) and
/// puts back the mode of each file whose mode alone changed (`git checkout` from the index, whose content is the same).
/// Then git's own check before a removal or a take-over finds nothing. With work there it does nothing and returns
/// false: a worktree that stays is left as it is. Returns true when nothing but scratch and mode changes was there.
pub fn tidy(dir: &Path) -> Result<bool, AgentError> {
    let sorted = sort_changes(dir)?;
    if !sorted.work.is_empty() {
        return Ok(false);
    }
    restore_modes(dir)?;
    delete_scratch(dir, &sorted.scratch)?;
    Ok(true)
}

/// HT-168: Remove anyway's first step, after you confirmed: deletes the untracked scratch of the checkout at `dir`
/// (`SCRATCH`), also beside work, so git's stash gets only the files Settings → Data named. Returns how many entries it
/// deleted.
pub fn clear_scratch(dir: &Path) -> Result<usize, AgentError> {
    let sorted = sort_changes(dir)?;
    delete_scratch(dir, &sorted.scratch)?;
    Ok(sorted.scratch.len())
}

/// `git checkout` of the files whose mode alone changed (`mode_only`), a hundred at a time.
fn restore_modes(dir: &Path) -> Result<(), AgentError> {
    let paths = mode_only(dir)?;
    for chunk in paths.chunks(100) {
        let mut args = vec!["--literal-pathspecs", "checkout", "--quiet", "--"];
        args.extend(chunk.iter().map(String::as_str));
        git(dir, &args)?;
    }
    Ok(())
}

/// Deletes the untracked scratch `paths` (relative to the checkout at `dir`, from git status): a folder with all it
/// holds, a file or link as itself (`remove_link`), then each folder above it that it left empty, up to the checkout.
/// A path that leaves the checkout (`..`, a root) is skipped. Goes on past what it can't delete, and returns the first
/// error.
fn delete_scratch(dir: &Path, paths: &[String]) -> Result<(), AgentError> {
    use std::path::Component;
    let mut first: Option<std::io::Error> = None;
    for p in paths {
        let rel = Path::new(p.trim_end_matches('/'));
        if rel.as_os_str().is_empty() || !rel.components().all(|c| matches!(c, Component::Normal(_))) {
            continue;
        }
        let path = dir.join(rel);
        let done = match std::fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
            Ok(m) if m.is_dir() => std::fs::remove_dir_all(&path),
            Ok(_) => remove_link(&path),
        };
        if let Err(e) = done {
            first.get_or_insert(e);
            continue;
        }
        let mut up = rel.parent();
        while let Some(folder) = up.filter(|f| !f.as_os_str().is_empty()) {
            if std::fs::remove_dir(dir.join(folder)).is_err() {
                break;
            }
            up = folder.parent();
        }
    }
    first.map_or(Ok(()), |e| Err(e.into()))
}

/// Puts every uncommitted change in the checkout at `dir`, untracked files included (not ignored ones), in git's stash
/// with `message` (`git stash push --include-untracked`), so the checkout can go without losing them. The stash is the
/// repository's, shared by all its worktrees: `git stash list` in the main checkout shows it too. With nothing to stash
/// it does nothing. An error says why, in plain words where Gizai knows them.
///
/// GA-350: refused when the checkout has a nested repository (`nested_repositories`): git stash looks inside it, with
/// that repository's own settings, and has no option to leave submodules out. GA-357: and when it has a submodule whose
/// folder name isn't valid UTF-8, with "Hersir doesn't stash there: " and `NOT_UTF8_SUBMODULE`; GA-361: or isn't in
/// NFC, with `TWO_WAY_SUBMODULE`.
pub fn stash_all(dir: &Path, message: &str) -> Result<(), AgentError> {
    let (mut cmd, refused) = command_in(dir);
    if let Some(why) = refused {
        return Err(AgentError::Git(why));
    }
    let nested = nested_repositories(dir).map_err(|e| name_said("Hersir doesn't stash there", e))?;
    if !nested.is_empty() {
        return Err(AgentError::Git(format!("Hersir doesn't stash there: it has {}, whose settings git's stash would run",
                                           nested_said(&nested))));
    }
    let out = cmd.args(["stash", "push", "--include-untracked", "-m", message])
        .stdin(std::process::Stdio::null()).env("GIT_TERMINAL_PROMPT", "0").output()
        .map_err(|e| AgentError::Git(format!("can't run git: {e}")))?;
    if out.status.success() {
        return Ok(());
    }
    let said = format!("{}\n{}", String::from_utf8_lossy(&out.stderr), String::from_utf8_lossy(&out.stdout));
    if said.contains("Please tell me who you are") || said.contains("unable to auto-detect email address") {
        return Err(AgentError::Git("git doesn't know who you are: set your name and email with git config --global user.name \
                                    \"Your Name\" and git config --global user.email you@example.com, then try again".into()));
    }
    // git's own error line (a lock file's comes before its advice), else its last line
    let lines: Vec<&str> = said.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let why = lines.iter().find_map(|l| l.strip_prefix("fatal: ").or_else(|| l.strip_prefix("error: ")))
        .or(lines.last().copied()).unwrap_or("git failed");
    Err(AgentError::Git(why.to_string()))
}

/// Why a git command that talks to a remote failed.
enum Failure {
    /// Everything git said.
    Said(String),
    NoAnswer(Duration),
    CantRun(String),
}

impl Failure {
    /// git's own last line.
    fn last_line(self) -> String {
        match self {
            Failure::Said(said) => said.trim().lines().last().unwrap_or("git failed").to_string(),
            Failure::NoAnswer(limit) => format!("no answer within {} s", limit.as_secs()),
            Failure::CantRun(e) => e,
        }
    }

    /// What it means for a push, in plain words.
    fn problem(self, over: &PushOver) -> Problem {
        match self {
            Failure::Said(said) => connection::push_problem(&said, over),
            Failure::NoAnswer(limit) => connection::push_no_answer(over, limit),
            Failure::CantRun(e) => Problem::plain(e),
        }
    }
}

/// git without prompts, ended after `limit`: no terminal and no askpass program, ssh in batch mode (unless you set your
/// own ssh command), no hooks (`git_command`), and `config` as `-c` settings for this one command.
fn quiet(repo: &Path, config: &[String], args: &[&str], limit: Duration) -> Result<String, Failure> {
    let (mut cmd, refused) = command_in(repo);
    if let Some(why) = refused {
        return Err(Failure::CantRun(why));
    }
    for c in config {
        cmd.arg("-c").arg(c);
    }
    // an empty GIT_ASKPASS turns off every askpass program for git (GIT_ASKPASS, core.askPass, SSH_ASKPASS)
    cmd.args(args).env("GIT_TERMINAL_PROMPT", "0").env("GIT_ASKPASS", "").env("SSH_ASKPASS_REQUIRE", "never");
    if std::env::var_os("GIT_SSH_COMMAND").is_none() {
        cmd.env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes");
    }
    match github::run(cmd, None, limit) {
        Ok((true, out, _)) => Ok(out.trim_end().to_string()),
        Ok((false, _, err)) => Err(Failure::Said(err)),
        Err(e) if e.kind() == std::io::ErrorKind::TimedOut => Err(Failure::NoAnswer(limit)),
        Err(e) => Err(Failure::CantRun(format!("can't run git: {e}"))),
    }
}
