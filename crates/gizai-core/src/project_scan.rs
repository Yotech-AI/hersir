//! The git repositories in a folder, for the first start's "Your projects" step. It reads files only (folder names,
//! `.git/config`, `.git/HEAD` and the branches in `.git/refs` and `.git/packed-refs`, the end of `.git/logs/HEAD`, and
//! the names of a repository's top files). No git runs, so a repository's hooks and settings can't start anything.
//!
//! A repository is the folder itself, a folder in it, or a folder one level deeper (`~/projects/<client>/<repo>`).
//! Hidden folders, links, `node_modules`, `vendor`, `target` and `dist` are skipped.
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{MAIN_SEPARATOR, Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The most repositories one scan lists.
pub const MAX: usize = 500;
const SKIP: [&str; 4] = ["node_modules", "vendor", "target", "dist"];
/// Where projects usually are in a home folder, in the order `guess` tries them.
pub const USUAL: [&str; 14] = ["projects", "Projects", "code", "Code", "dev", "Developer", "src", "repos", "git", "GitHub", "Sites", "Herd",
                               "workspace", "work"];
const CONFIG_BYTES: u64 = 256 * 1024;
const HEAD_BYTES: u64 = 1024;
const PACKED_BYTES: u64 = 1024 * 1024;
const LOG_BYTES: u64 = 4096;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundRepo {
    pub path: String,
    pub name: String,
    /// origin's link, written as a project's is (`repo_url::normalize`).
    pub remote_url: Option<String>,
    /// The branch cards start from: origin's default, else main or master, else the one checked out.
    pub branch: Option<String>,
    /// What its top files say it is built with, at most two: "Laravel", "Next.js".
    pub stack: Vec<String>,
    /// When HEAD last moved (a commit, a checkout or a pull), in ms.
    pub last_activity_at: Option<i64>,
    /// The project that has this folder already.
    pub project: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectScan {
    pub folder: String,
    /// By name.
    pub repos: Vec<FoundRepo>,
    /// What couldn't be read, as sentences for the screen.
    pub problems: Vec<String>,
}

/// The repositories in `folder`. `projects` are the projects there are, as (name, folder).
pub fn scan(folder: &Path, projects: &[(String, PathBuf)]) -> ProjectScan {
    let mut out = ProjectScan { folder: folder.display().to_string(), repos: vec![], problems: vec![] };
    if !folder.is_absolute() {
        out.problems.push(format!("Give the folder's full path, like ~{MAIN_SEPARATOR}projects."));
        return out;
    }
    if !folder.is_dir() {
        out.problems.push(format!("There is no folder at {}.", folder.display()));
        return out;
    }
    let mut found = match repos_in(folder) {
        Ok(found) => found,
        Err(e) => {
            out.problems.push(format!("Can't read {}: {e}", folder.display()));
            return out;
        }
    };
    if found.len() > MAX {
        found.truncate(MAX);
        out.problems.push(format!("Only the first {MAX} repositories are listed."));
    }
    let known: HashMap<PathBuf, &str> = projects.iter().filter_map(|(name, dir)| Some((fs::canonicalize(dir).ok()?, name.as_str()))).collect();
    out.repos = found.iter().map(|dir| describe(dir, &known)).collect();
    out.repos.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.path.cmp(&b.path)));
    out
}

/// The first usual projects folder in `home` that holds a repository, written as it is on disk: where names are the
/// same in any case, `~/projects` finds `~/Projects`.
pub fn guess(home: &Path) -> Option<PathBuf> {
    let dir = USUAL.iter().map(|name| home.join(name)).find(|dir| repos_in(dir).is_ok_and(|found| !found.is_empty()))?;
    Some(crate::folders::on_disk(&dir).unwrap_or(dir))
}

/// Stops soon after `MAX`: `scan` says when there are more.
fn repos_in(folder: &Path) -> std::io::Result<Vec<PathBuf>> {
    if is_repo(folder) {
        return Ok(vec![folder.to_path_buf()]);
    }
    let mut found = vec![];
    for child in subfolders(folder)? {
        if is_repo(&child) {
            found.push(child);
        } else {
            found.extend(subfolders(&child).unwrap_or_default().into_iter().filter(|dir| is_repo(dir)));
        }
        if found.len() > MAX {
            break;
        }
    }
    Ok(found)
}

/// A `.git` file is a worktree or a submodule of another repository, so it doesn't count.
fn is_repo(dir: &Path) -> bool {
    fs::symlink_metadata(dir.join(".git")).is_ok_and(|m| m.is_dir())
}

fn subfolders(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir)?.filter_map(Result::ok)
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            // `file_type` doesn't follow a link, so a linked folder is never walked into
            !name.starts_with('.') && !SKIP.contains(&&*name) && entry.file_type().is_ok_and(|t| t.is_dir())
        })
        .map(|entry| entry.path())
        .collect();
    out.sort();
    Ok(out)
}

fn describe(dir: &Path, known: &HashMap<PathBuf, &str>) -> FoundRepo {
    let git = dir.join(".git");
    FoundRepo {
        path: dir.display().to_string(),
        name: dir.file_name().map_or_else(|| dir.display().to_string(), |name| name.to_string_lossy().into_owned()),
        remote_url: origin(&git),
        branch: main_branch(&git),
        stack: stack(dir),
        last_activity_at: last_activity(&git),
        project: fs::canonicalize(dir).ok().and_then(|real| known.get(&real).map(|name| name.to_string())),
    }
}

/// Up to `limit` bytes of a plain file, from its start or its end. Anything else (a folder, a pipe, a device) isn't
/// opened: a read from one could wait for ever or never end.
fn read(path: &Path, limit: u64, from_end: bool) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let mut file = File::open(path).ok()?;
    if from_end {
        file.seek(SeekFrom::Start(meta.len().saturating_sub(limit))).ok()?;
    }
    let mut bytes = vec![];
    file.take(limit).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn origin(git: &Path) -> Option<String> {
    let config = read(&git.join("config"), CONFIG_BYTES, false)?;
    let mut in_origin = false;
    for line in config.lines().map(str::trim) {
        if line.starts_with('[') {
            in_origin = line.split_whitespace().collect::<String>().eq_ignore_ascii_case("[remote\"origin\"]");
        } else if in_origin && let Some((key, value)) = line.split_once('=') && key.trim().eq_ignore_ascii_case("url") {
            // `normalize` refuses a link git could read as an option
            return crate::repo_url::normalize(value.trim().trim_matches('"')).ok().flatten().map(|link| link.url);
        }
    }
    None
}

/// The branch cards start from, which isn't the one you happen to be on: origin's default, else `main` or `master`
/// when the repository has one, else the branch checked out.
fn main_branch(git: &Path) -> Option<String> {
    let named = |file: &str, prefix: &str| branch_name(read(&git.join(file), HEAD_BYTES, false)?.trim().strip_prefix(prefix)?);
    named("refs/remotes/origin/HEAD", "ref: refs/remotes/origin/")
        .or_else(|| ["main", "master"].into_iter().find(|name| has_branch(git, name)).map(str::to_string))
        .or_else(|| named("HEAD", "ref: refs/heads/"))
}

/// Git gets a project's branch as an argument: a name it could read as an option, or one with a space, is left out.
/// So is one that starts with a dot, which no branch does: a repository in git's reftable format has `.invalid` in
/// HEAD, and its real branches aren't in files.
fn branch_name(name: &str) -> Option<String> {
    let fine = !name.is_empty() && !name.starts_with(['-', '.']) && !name.chars().any(|c| c.is_whitespace() || c.is_control());
    fine.then(|| name.to_string())
}

fn has_branch(git: &Path, name: &str) -> bool {
    let packed = format!(" refs/heads/{name}");
    git.join("refs/heads").join(name).is_file()
        || read(&git.join("packed-refs"), PACKED_BYTES, false).is_some_and(|refs| refs.lines().any(|line| line.ends_with(&packed)))
}

/// The time on the last line of `.git/logs/HEAD`: "<old> <new> <name> <email> <seconds> <zone>\t<what>".
fn last_activity(git: &Path) -> Option<i64> {
    let tail = read(&git.join("logs/HEAD"), LOG_BYTES, true)?;
    let (who, _) = tail.lines().next_back()?.split_once('\t')?;
    let seconds: i64 = who.split_whitespace().rev().nth(1)?.parse().ok()?;
    seconds.checked_mul(1000)
}

fn stack(dir: &Path) -> Vec<String> {
    let names: Vec<String> = fs::read_dir(dir).map(|entries| entries.filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    let has = |name: &str| names.iter().any(|n| n == name);
    let starts = |prefix: &str| names.iter().any(|n| n.starts_with(prefix));
    let ends = |suffix: &str| names.iter().any(|n| n.ends_with(suffix));
    // The last three are named only when nothing more specific matched.
    let rules = [
        ("Laravel", has("artisan")),
        ("WordPress", has("wp-config.php") || has("wp-content")),
        ("Next.js", starts("next.config.")),
        ("Nuxt", starts("nuxt.config.")),
        ("Astro", starts("astro.config.")),
        ("SvelteKit", starts("svelte.config.")),
        ("Expo", has("app.json") && has("package.json") && (has("expo-env.d.ts") || starts("eas."))),
        ("Flutter", has("pubspec.yaml")),
        ("Rust", has("Cargo.toml")),
        ("Go", has("go.mod")),
        ("Python", has("pyproject.toml") || has("requirements.txt")),
        ("Ruby", has("Gemfile")),
        ("Swift", ends(".xcodeproj") || has("Package.swift")),
        ("Vite", starts("vite.config.")),
        ("PHP", has("composer.json")),
        ("Node", has("package.json")),
    ];
    let general = ["Vite", "PHP", "Node"];
    let mut out: Vec<String> = vec![];
    for (name, matches) in rules {
        if matches && out.len() < 2 && !(general.contains(&name) && !out.is_empty()) {
            out.push(name.into());
        }
    }
    out
}
