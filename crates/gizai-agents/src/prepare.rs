//! Gets a card's new worktree ready before its agent starts, in this order: paths copied from the main checkout (a warm
//! build, the .env), dependencies that are still missing installed, then the project's setup command. Commands never
//! prompt (stdin is closed) and are ended, with everything they started, after a time limit.
use std::ffi::OsStr;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::os::{self, End};
use crate::run_memory::{OomWatch, Slice};

/// How long one install or setup command may take.
pub const COMMAND_LIMIT: Duration = Duration::from_secs(20 * 60);
/// How long copying one path may take (a copy without reflinks, of a large target/, is slow).
const COPY_LIMIT: Duration = Duration::from_secs(30 * 60);
/// How much of a failed command's output is kept (the end of it).
const TAIL_CHARS: usize = 1500;
/// What Hersir's log calls the project's setup command, never showing its text (GA-281): that text can hold a secret as
/// a plain argument that no redaction rule can tell from other words (`composer config http-basic.<host> <user> <key>`,
/// `docker login -p …`), and users send us that log. The card shows the text.
const SETUP_COMMAND: &str = "the setup command";

/// A project's way of preparing a new worktree (project form → New worktrees).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Prepare {
    /// Files and folders copied from the main checkout with `cp --reflink=auto` (on macOS `cp -c`, a clone), relative to
    /// it (".env", "node_modules/"). A path the main checkout doesn't have, or the worktree already has, is skipped. A
    /// file of these that a worktree changed is saved before the worktree goes (`save_changed_copies`, HT-162).
    pub copy: Vec<String>,
    /// Install what is still missing: `composer install` for a composer.json without vendor/, and `npm ci` (with a
    /// package-lock.json; else `npm install`, which writes no lock file) for a package.json without node_modules/.
    pub install: bool,
    /// A command run with bash in the worktree after the install (a migration, a build).
    pub setup: Option<String>,
}

/// What preparing did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Prepared {
    /// The paths it copied.
    pub copied: Vec<String>,
    /// The paths it skipped: the main checkout doesn't have them, or the worktree already does.
    pub skipped: Vec<String>,
    /// Copies that failed, and why. Nothing of them is left, so the install still fills in a dependency folder.
    pub failed: Vec<(String, String)>,
    /// The install commands it ran ("composer install", "npm ci").
    pub installed: Vec<String>,
    /// Whether it ran the setup command.
    pub setup: bool,
}

impl Prepared {
    /// What it did, in one line ("copied .env, node_modules/; ran npm ci and the setup command"); "" for nothing.
    pub fn summary(&self) -> String {
        let mut said = vec![];
        if !self.copied.is_empty() {
            said.push(format!("copied {}", self.copied.join(", ")));
        }
        for (path, why) in &self.failed {
            said.push(format!("couldn't copy {path} ({why})"));
        }
        let mut ran: Vec<String> = self.installed.clone();
        if self.setup {
            ran.push(SETUP_COMMAND.into());
        }
        if !ran.is_empty() {
            said.push(format!("ran {}", ran.join(" and ")));
        }
        said.join("; ")
    }
}

/// A command that failed while preparing.
#[derive(Debug, Clone, PartialEq)]
pub struct PrepareFailed {
    /// The command, as you'd type it ("composer install", or the setup command).
    pub command: String,
    /// What went wrong: "failed (exit code 1)", "couldn't start: composer isn't installed", "was stopped after 20 minutes".
    pub why: String,
    /// The end of its output.
    pub output: String,
    /// Whether `command` is the project's setup command, which Hersir's log names rather than shows (`logged`).
    pub setup: bool,
}

impl PrepareFailed {
    /// What failed and why, in one line for Hersir's log: "composer install failed (exit code 1)", and for the project's
    /// setup command "the setup command failed (exit code 3)", without its text (`SETUP_COMMAND`). The card gets all of
    /// it, its output too (`Display`).
    pub fn logged(&self) -> String {
        format!("{} {}", if self.setup { SETUP_COMMAND } else { &self.command }, self.why)
    }
}

impl std::fmt::Display for PrepareFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.command, self.why)?;
        if !self.output.is_empty() {
            write!(f, ":\n{}", self.output)?;
        }
        Ok(())
    }
}

/// A dependency folder the install looks after.
struct Dep {
    manifest: &'static str,
    folder: &'static str,
    /// Lock files: a dependency folder whose lock file changed is installed again in a reused worktree.
    locks: &'static [&'static str],
}

const DEPS: [Dep; 2] = [
    Dep { manifest: "composer.json", folder: "vendor", locks: &["composer.lock"] },
    Dep { manifest: "package.json", folder: "node_modules", locks: &["package-lock.json", "npm-shrinkwrap.json"] },
];

/// Prepares the worktree `wt` of the repository whose main checkout is `main`: copies, then installs, then the setup
/// command; the first command that fails stops it. `since` is the commit a reused worktree's dependency folders were
/// installed for: a folder whose lock file (else its composer.json or package.json) changed since then is installed
/// again. `path` is the PATH the commands get (None: Gizai's own).
pub fn prepare(main: &Path, wt: &Path, p: &Prepare, since: Option<&str>, path: Option<&OsStr>) -> Result<Prepared, PrepareFailed> {
    prepare_in(main, wt, p, since, path, None)
}

/// `prepare` with every command in a scope of its own in `slice`, the slice of Gizai's agent runs (Linux, GA-202): the
/// memory limit for agent runs covers them too, and what a command leaves running in its scope ends with it (GA-211).
/// None: outside it, as `prepare`.
pub fn prepare_in(main: &Path, wt: &Path, p: &Prepare, since: Option<&str>, path: Option<&OsStr>, slice: Option<&Slice>)
    -> Result<Prepared, PrepareFailed> {
    let copied = copy_in(main, wt, p, path, slice);
    install_in(wt, p, since, path, slice, copied)
}

/// `prepare_in`'s first part: only the copies from the main checkout `main` (GA-191). The one part that reads `main`, so
/// the only part an update of `main` must wait for. A copy that fails leaves nothing behind and is noted in `failed`.
pub fn copy_in(main: &Path, wt: &Path, p: &Prepare, path: Option<&OsStr>, slice: Option<&Slice>) -> Prepared {
    let main = main.canonicalize().unwrap_or_else(|_| main.to_path_buf());
    let mut out = Prepared::default();
    for entry in &p.copy {
        let Some(rel) = copy_path(entry) else {
            out.skipped.push(entry.clone());
            continue;
        };
        let (from, to) = (main.join(rel), wt.join(rel));
        if std::fs::symlink_metadata(&from).is_err() || std::fs::symlink_metadata(&to).is_ok() {
            out.skipped.push(entry.clone());
            continue;
        }
        match copy(&from, &to, path, slice) {
            Ok(()) => out.copied.push(entry.clone()),
            Err(why) => {
                // a half copy would pass for a dependency folder that is already there
                let _ = if to.is_dir() { std::fs::remove_dir_all(&to) } else { std::fs::remove_file(&to) };
                out.failed.push((entry.clone(), why));
            }
        }
    }
    out
}

/// One entry of a project's copy list as the path `copy_in` copies, relative to the checkouts: without "./" in front and
/// "/" at the end (".env", "node_modules"). None for one it never copies: empty, from the root, or with ".." or ".git" in
/// it (on Windows also a drive, or `\` between those).
pub fn copy_path(entry: &str) -> Option<&str> {
    let rel = entry.trim().trim_start_matches("./").trim_end_matches('/');
    let unsafe_path = rel.is_empty() || rel.starts_with('/') || rel.split('/').any(|c| c == ".." || c == ".git")
        // Windows: a drive or a root, and `\` between folders too
        || (cfg!(windows) && (rel.contains(':') || rel.starts_with('\\') || rel.split('\\').any(|c| c == ".." || c == ".git")));
    (!unsafe_path).then_some(rel)
}

/// HT-162: before a card's worktree `wt` goes, saves the project's copied paths (`copy`, the list `copy_in` copies from
/// the main checkout `main`) that differ there: they are ignored files, such as a .env, which git deletes with the
/// worktree. Each file of the list that `wt` has and whose bytes differ from `main`'s (or that `main` no longer has) is
/// copied to `to`/<its path>, in place of what an earlier removal saved there. Returns the paths it saved, as `copy_path`
/// reads them (".env"), in the list's order.
///
/// Saves nothing for a path that is the same as `main`'s, missing in `wt`, or a folder there (vendor/, node_modules/ and
/// target/ are built, not edited, and the whole worktree is never kept for it). Never follows a symlink in `wt`: a path
/// that is one, or lies in a folder that is one, saves nothing. `main`'s file is only read, to compare. Err: the path it
/// couldn't save and why; what it saved before that stays.
pub fn save_changed_copies(main: &Path, wt: &Path, copy: &[String], to: &Path) -> Result<Vec<String>, (String, String)> {
    let mut saved: Vec<String> = vec![];
    for entry in copy {
        let Some(rel) = copy_path(entry) else { continue };
        if saved.iter().any(|s| s == rel) {
            continue;
        }
        let Some(ours) = plain_file(wt, rel) else { continue };
        if same_file(&ours, &main.join(rel)) {
            continue;
        }
        // a worktree that stayed is tried again (Hersir's own pass, every few minutes): what is saved already isn't copied again
        let dest = to.join(rel);
        if !plain_file(to, rel).is_some_and(|d| same_file(&ours, &d)) {
            save_file(&ours, &dest).map_err(|e| (rel.to_string(), e.to_string()))?;
        }
        saved.push(rel.to_string());
    }
    Ok(saved)
}

/// `dir`/`rel` when it is a plain file there that is reached without a symlink: neither it nor a folder on the way is
/// one (on Windows a junction counts as one too).
fn plain_file(dir: &Path, rel: &str) -> Option<PathBuf> {
    let parts: Vec<&str> = rel.split(|c| c == '/' || (cfg!(windows) && c == '\\')).filter(|c| !c.is_empty() && *c != ".").collect();
    let mut here = dir.to_path_buf();
    for (i, part) in parts.iter().enumerate() {
        here.push(part);
        let m = std::fs::symlink_metadata(&here).ok()?;
        let last = i + 1 == parts.len();
        if m.file_type().is_symlink() || (last && !m.is_file()) || (!last && !m.is_dir()) {
            return None;
        }
    }
    (!parts.is_empty()).then_some(here)
}

/// Whether the plain file `ours` has the same bytes as the file at `theirs` (false when that is gone or not a file).
fn same_file(ours: &Path, theirs: &Path) -> bool {
    let (Ok(a), Ok(b)) = (std::fs::symlink_metadata(ours), std::fs::metadata(theirs)) else { return false };
    if !b.is_file() || a.len() != b.len() {
        return false;
    }
    same_bytes(ours, theirs).unwrap_or(false)
}

fn same_bytes(a: &Path, b: &Path) -> std::io::Result<bool> {
    let (mut a, mut b) = (std::fs::File::open(a)?, std::fs::File::open(b)?);
    let (mut x, mut y) = (vec![0u8; 64 * 1024], vec![0u8; 64 * 1024]);
    loop {
        let (n, m) = (read_full(&mut a, &mut x)?, read_full(&mut b, &mut y)?);
        if n != m || x[..n] != y[..m] {
            return Ok(false);
        }
        if n == 0 {
            return Ok(true);
        }
    }
}

/// Reads until `buf` is full or the file ends; how much it read.
fn read_full(f: &mut std::fs::File, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match f.read(&mut buf[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(n)
}

/// Copies the plain file `from` to `to`, its folders made first. What is at `to` goes first, a link there as a link.
fn save_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if let Ok(m) = std::fs::symlink_metadata(to) {
        if m.is_dir() { std::fs::remove_dir_all(to)? } else { std::fs::remove_file(to)? }
    }
    std::fs::copy(from, to).map(|_| ())
}

/// `prepare_in`'s second part, in the worktree `wt` only: the installs of what is still missing, then the setup command,
/// added to what `copy_in` did (`copied`). The first command that fails stops it.
pub fn install_in(wt: &Path, p: &Prepare, since: Option<&str>, path: Option<&OsStr>, slice: Option<&Slice>, copied: Prepared)
    -> Result<Prepared, PrepareFailed> {
    let mut out = copied;
    if p.install {
        for dep in &DEPS {
            if !wt.join(dep.manifest).is_file() {
                continue;
            }
            let missing = !wt.join(dep.folder).is_dir();
            if !missing && !since.is_some_and(|s| lock_changed(wt, s, dep)) {
                continue;
            }
            let (shown, program, args) = install_command(wt, dep);
            run(Shown::Own(&shown), program, args, wt, path, COMMAND_LIMIT, slice)?;
            out.installed.push(shown);
        }
    }
    if let Some(cmd) = p.setup.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
        run(Shown::Setup(cmd), bash(cmd, path)?, &["-c", cmd], wt, path, COMMAND_LIMIT, slice)?;
        out.setup = true;
    }
    Ok(out)
}

/// The bash that runs the setup command `shown`: `bash` on Linux and macOS, Git Bash on Windows (`os::git_bash`, looked
/// for on `path`, else Gizai's own PATH). Windows without Git for Windows has none.
fn bash(shown: &str, path: Option<&OsStr>) -> Result<PathBuf, PrepareFailed> {
    let own = std::env::var_os("PATH").unwrap_or_default();
    os::git_bash(path.unwrap_or(&own)).ok_or_else(|| {
        Shown::Setup(shown).failed("couldn't start: it runs in Git Bash, and Git for Windows isn't installed".into(), String::new())
    })
}

/// Installs the dependency folder `folder` ("vendor" or "node_modules") in the checkout `dir` the way `prepare` does
/// (composer install; npm ci with a package-lock.json, else npm install), without prompts and within `COMMAND_LIMIT`.
/// Returns the command as shown ("npm ci") and the end of what it printed. Used for the update of a project's own
/// checkout and of a folder open in the Editor (`checkout::update`).
pub fn install(dir: &Path, folder: &str, path: Option<&OsStr>) -> Result<(String, String), PrepareFailed> {
    let Some(dep) = DEPS.iter().find(|d| d.folder == folder) else {
        return Err(Shown::Own(&format!("installing {folder}/")).failed("isn't something Hersir installs".into(), String::new()));
    };
    let (shown, program, args) = install_command(dir, dep);
    let printed = run(Shown::Own(&shown), program, args, dir, path, COMMAND_LIMIT, None)?;
    Ok((shown, printed))
}

/// What a project's copy list could start with, from its main checkout: .env when it has one, vendor/ for a
/// composer.json, node_modules/ for a package.json and target/ for a Cargo.toml.
pub fn suggest_copy(main: &Path) -> Vec<String> {
    let mut out = vec![];
    if main.join(".env").is_file() {
        out.push(".env".to_string());
    }
    for (manifest, folder) in [("composer.json", "vendor/"), ("package.json", "node_modules/"), ("Cargo.toml", "target/")] {
        if main.join(manifest).is_file() {
            out.push(folder.to_string());
        }
    }
    out
}

/// The install for `dep`: (as shown, program, arguments). Never prompts, and never rewrites a lock file.
fn install_command(wt: &Path, dep: &Dep) -> (String, &'static str, &'static [&'static str]) {
    if dep.folder == "vendor" {
        return ("composer install".into(), "composer", &["install", "--no-interaction", "--no-progress", "--no-ansi"]);
    }
    if dep.locks.iter().any(|l| wt.join(l).is_file()) {
        ("npm ci".into(), "npm", &["ci", "--no-audit", "--no-fund"])
    } else {
        ("npm install".into(), "npm", &["install", "--no-package-lock", "--no-audit", "--no-fund"])
    }
}

/// Whether `dep`'s lock file (or, without one, its manifest) differs between commit `since` and the worktree's HEAD.
fn lock_changed(wt: &Path, since: &str, dep: &Dep) -> bool {
    let blob = |rev: &str, file: &str| -> Option<String> {
        let out = crate::worktree::git_command(wt).args(["rev-parse", "--verify", "--quiet", &format!("{rev}:{file}")]).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
    };
    let mut files: Vec<&str> = dep.locks.iter().copied().filter(|f| blob(since, f).is_some() || blob("HEAD", f).is_some()).collect();
    if files.is_empty() {
        files.push(dep.manifest);
    }
    files.iter().any(|f| blob(since, f) != blob("HEAD", f))
}

/// `cp --reflink=auto` (instant on btrfs and XFS, a plain copy elsewhere), keeping modes, times and symlinks. HT-162: on
/// macOS `cp -c`, a clone on APFS, and when that fails (another file system) a plain `cp -a`, after what the clone left
/// is removed (`to` wasn't there before: `copy_in` skips a path the worktree has).
fn copy(from: &Path, to: &Path, path: Option<&OsStr>, slice: Option<&Slice>) -> Result<(), String> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let (cp, tries) = cp_program(path)?;
    let mut failed = String::new();
    for (i, options) in tries.iter().enumerate() {
        if i > 0 {
            remove_copy(to)?;
        }
        let mut args: Vec<&OsStr> = options.iter().map(OsStr::new).collect();
        args.extend([OsStr::new("--"), from.as_os_str(), to.as_os_str()]);
        match run(Shown::Own("cp"), &cp, &args, to.parent().unwrap_or(to), path, COPY_LIMIT, slice) {
            Ok(_) => return Ok(()),
            Err(f) => {
                let detail = f.output.lines().last().unwrap_or_default().trim().to_string();
                failed = if detail.is_empty() { f.why } else { detail };
            }
        }
    }
    Err(failed)
}

/// What a failed copy left at `to`, removed (a link as a link), so the next try starts clean.
fn remove_copy(to: &Path) -> Result<(), String> {
    match std::fs::symlink_metadata(to) {
        Ok(m) if m.is_dir() => std::fs::remove_dir_all(to).map_err(|e| e.to_string()),
        Ok(_) => std::fs::remove_file(to).map_err(|e| e.to_string()),
        Err(_) => Ok(()),
    }
}

/// The cp `copy` runs, with its options, in the order it tries them: on Linux GNU cp with `--reflink=auto`; on macOS its
/// own cp, which has no `--reflink`: `cp -c`, which clones each file on APFS (HT-162), then a plain `cp -a` when that
/// fails; on Windows, which has no cp, the GNU cp that comes with Git for Windows, next to its Git Bash
/// (`<Git>\usr\bin\cp.exe`).
fn cp_program(path: Option<&OsStr>) -> Result<(PathBuf, &'static [&'static [&'static str]]), String> {
    #[cfg(target_os = "macos")]
    {
        let _ = path;
        Ok((PathBuf::from("cp"), &[&["-a", "-c"], &["-a"]]))
    }
    #[cfg(windows)]
    {
        let own = std::env::var_os("PATH").unwrap_or_default();
        let missing = || "copying needs the cp of Git for Windows, which isn't installed".to_string();
        // <Git>\bin\bash.exe has it in <Git>\usr\bin; a CLAUDE_CODE_GIT_BASH_PATH may name <Git>\usr\bin\bash.exe itself
        let bash = os::git_bash(path.unwrap_or(&own)).ok_or_else(missing)?;
        let dir = bash.parent().ok_or_else(missing)?;
        let cp = [dir.join("cp.exe"), dir.parent().map(|git| git.join("usr").join("bin").join("cp.exe")).unwrap_or_default()]
            .into_iter().find(|c| c.is_file()).ok_or_else(missing)?;
        Ok((cp, &[&["-a", "--reflink=auto"]]))
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = path;
        Ok((PathBuf::from("cp"), &[&["-a", "--reflink=auto"]]))
    }
}

/// A command `run` runs, as you'd type it: one of Hersir's own ("composer install", "npm ci", "cp"), or the project's
/// setup command, whose text Hersir's log leaves out (`SETUP_COMMAND`).
#[derive(Clone, Copy)]
enum Shown<'a> {
    Own(&'a str),
    Setup(&'a str),
}

impl Shown<'_> {
    /// Its failure: `why`, and the end of its output.
    fn failed(self, why: String, output: String) -> PrepareFailed {
        let (command, setup) = match self { Shown::Own(c) => (c, false), Shown::Setup(c) => (c, true) };
        PrepareFailed { command: command.to_string(), why, output, setup }
    }

    /// How Hersir's log names it: one of Hersir's own commands in backquotes, the setup command as `SETUP_COMMAND`.
    fn logged(self) -> String {
        match self { Shown::Own(c) => format!("`{c}`"), Shown::Setup(_) => SETUP_COMMAND.to_string() }
    }
}

/// Runs `program args` in `dir` without prompts and returns the end of its output. After `limit` it is ended, with
/// everything it started (its own process group, a Job Object on Windows: `os::Tree`). With `slice` it starts in a
/// scope of its own there (`Slice::scoped`), a failure says when Linux ended a process in it at a memory limit, and
/// which one (all runs together, or its own per run), and what it left running in its scope outside its group ends with
/// it (GA-211); Hersir's log names that command as `shown` says (`Shown::logged`).
fn run<S: AsRef<OsStr>>(shown: Shown<'_>, program: impl AsRef<OsStr>, args: &[S], dir: &Path, path: Option<&OsStr>,
                        limit: Duration, slice: Option<&Slice>) -> Result<String, PrepareFailed> {
    let program = program.as_ref();
    let fail = |why: String, output: String| shown.failed(why, output);
    // a program that can't be found starts as before, so it fails the usual way
    let (mut cmd, slice, scope) = match slice.and_then(|s| Some((s.scoped_for(program, path)?, s))) {
        Some(((c, scope), s)) => (c, Some(s), Some(scope)),
        None => (os::command(program), None, None),
    };
    cmd.args(args).current_dir(dir)
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped())
        .env("COMPOSER_NO_INTERACTION", "1").env("npm_config_yes", "true").env("npm_config_update_notifier", "false")
        .env("npm_config_fund", "false").env("npm_config_audit", "false").env("GIT_TERMINAL_PROMPT", "0").env("NO_COLOR", "1");
    if let Some(p) = path {
        cmd.env("PATH", p);
    }
    // GA-369: at low CPU priority, as all agents' work
    let (mut child, tree) = os::spawn_agents_tree(&mut cmd).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => {
            fail(format!("couldn't start: {} isn't installed (or not on Hersir's PATH)", program.to_string_lossy()), String::new())
        }
        _ => fail(format!("couldn't start: {e}"), String::new()),
    })?;
    // whether its own limit (Memory per run, GA-277) ended a process, rather than the limit of all runs together
    let per_run = Arc::new(AtomicBool::new(false));
    let watch = slice.map(|s| {
        let per_run = per_run.clone();
        OomWatch::start_by_limit(s, child.id(), move |k| if k.own_limit { per_run.store(true, Ordering::SeqCst) })
    });
    let output = Arc::new(Mutex::new(Vec::<u8>::new()));
    let pipes: Vec<Box<dyn Read + Send>> = [
        child.stdout.take().map(|s| Box::new(s) as Box<dyn Read + Send>),
        child.stderr.take().map(|s| Box::new(s) as Box<dyn Read + Send>),
    ].into_iter().flatten().collect();
    let readers: Vec<_> = pipes.into_iter().map(|mut pipe| {
        let output = output.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            while let Ok(n) = pipe.read(&mut buf) {
                if n == 0 {
                    break;
                }
                let mut o = output.lock().unwrap();
                o.extend_from_slice(&buf[..n]);
                if o.len() > 256 * 1024 {
                    let cut = o.len() - 64 * 1024;
                    o.drain(..cut);
                }
            }
        })
    }).collect();
    let until = Instant::now() + limit;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(100)),
            _ => {
                tree.end_for(End::Kill, &format!("a worktree's {} reached its time limit", shown.logged()));
                let _ = child.wait();
                break None;
            }
        }
    };
    let ended_at_limit = watch.map(OomWatch::finish).unwrap_or(0) > 0;
    // what it left running in the background would hold its output open
    tree.end_for(End::Kill, &format!("a worktree's {} had ended, and it still ran in its process group", shown.logged()));
    // and so would what it left in its scope in a group of its own (`setsid`, a daemon): SIGTERM, SIGKILL 3 s later
    if let Some(scope) = scope {
        let left = scope.end_leftovers_for(Some(child.id()), &format!("a worktree's {} had ended, and it still ran in its scope", shown.logged()));
        if !left.is_empty() {
            // the project's setup command named, not shown (GA-281: users send us Hersir's log)
            let ended = crate::run_memory::leftovers_text(&left, &shown.logged());
            eprintln!("hersir: ended {}", crate::redact::hidden(&format!("{ended} in {}", dir.display())));
        }
    }
    for r in readers {
        let _ = r.join();
    }
    let text = tail(&String::from_utf8_lossy(&output.lock().unwrap()));
    let at_limit = match (ended_at_limit, per_run.load(Ordering::SeqCst)) {
        (false, _) => "",
        (true, false) => ": Linux ended a process in it at the memory limit for agent runs (Settings → Runs)",
        (true, true) => ": Linux ended a process in it at its memory limit per run (Settings → Runs → Memory per run)",
    };
    match status {
        Some(s) if s.success() => Ok(text),
        Some(s) => Err(fail(match s.code() {
            Some(code) => format!("failed (exit code {code}){at_limit}"),
            None => format!("was ended by a signal{at_limit}"),
        }, text)),
        None => Err(fail(format!("was stopped after {} minutes", limit.as_secs() / 60), text)),
    }
}

/// The end of a command's output, without terminal colours: at most `TAIL_CHARS` characters, from a line's start.
pub(crate) fn tail(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            // ESC [ … letter
            if chars.peek() == Some(&'[') {
                chars.next();
                while let Some(x) = chars.next() {
                    if x.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        if c != '\r' {
            plain.push(c);
        }
    }
    let plain = plain.trim();
    let count = plain.chars().count();
    if count <= TAIL_CHARS {
        return plain.to_string();
    }
    let end: String = plain.chars().skip(count - TAIL_CHARS).collect();
    match end.find('\n') {
        Some(i) if i + 1 < end.len() => format!("…\n{}", &end[i + 1..]),
        _ => format!("…{end}"),
    }
}

/// HT-116: the environment that lets a Rust project's runs share their compiled crates: `RUSTC_WRAPPER` set to sccache
/// when the worktree `wt` has a Cargo.toml at its top and sccache is on `path`. sccache keeps compiler output by its
/// inputs in one cache for every card (its own folder, `~/.cache/sccache` by default), so a new card's first build takes
/// what another card compiled, and two builds at once each write their own target/. Nothing when Hersir's own
/// environment already names a wrapper (`RUSTC_WRAPPER`, `CARGO_BUILD_RUSTC_WRAPPER`) or the project's `.cargo/config`
/// sets one: theirs stays.
///
/// Not one shared target/ (`CARGO_TARGET_DIR`) or build folder (`CARGO_BUILD_BUILD_DIR`) for the project: Cargo checks a
/// crate by its files' times, and two cards' crates have the same name, so a build there can take the other card's
/// program for its own and leave it in this card's target/ (tried on Cargo 1.100: card A's build after card B's said
/// "Finished" at once and its program printed B's text).
pub fn shared_rust_cache(wt: &Path, path: &OsStr) -> Vec<(String, String)> {
    if !wt.join("Cargo.toml").is_file() {
        return vec![];
    }
    if ["RUSTC_WRAPPER", "CARGO_BUILD_RUSTC_WRAPPER"].iter().any(|k| std::env::var_os(k).is_some_and(|v| !v.is_empty())) {
        return vec![];
    }
    let own = ["config.toml", "config"].iter()
        .filter_map(|f| std::fs::read_to_string(wt.join(".cargo").join(f)).ok())
        .any(|text| text.contains("rustc-wrapper") || text.contains("rustc_wrapper"));
    if own {
        return vec![];
    }
    match os::find_in("sccache", path) {
        Some(p) => vec![("RUSTC_WRAPPER".to_string(), p.to_string_lossy().to_string())],
        None => vec![],
    }
}

/// HT-166: whether Settings → Data says to install sccache: one of `folders` (the linked folders of the projects that
/// aren't archived) has a Cargo.toml at its top, and sccache is not on `path` (the PATH the runs use, looked up as
/// `shared_rust_cache` does). Without sccache each Rust card builds its own target/ from scratch.
pub fn sccache_hint<P: AsRef<Path>>(folders: &[P], path: &OsStr) -> bool {
    folders.iter().any(|f| f.as_ref().join("Cargo.toml").is_file()) && os::find_in("sccache", path).is_none()
}
