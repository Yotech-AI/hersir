//! A project's files for `>edit`, found on a thread of their own and sent in batches as they are found, so the finder
//! fills while a big repository is listed and the screen never waits for it.
//!
//! A git folder (or a folder in one): as git sees it, `git ls-files --cached --others --exclude-standard`: the tracked
//! files and the new ones `.gitignore` doesn't hide. Another folder, or no git: every file, skipping hidden folders,
//! `node_modules`, `vendor` and `target`. Paths are relative to the folder, with `/`.
use crate::finder::Item;
use std::collections::HashSet;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};

/// How many paths go in one batch.
const BATCH: usize = 2000;

/// The folders a folder without git skips, besides hidden ones.
pub const SKIPPED: &[&str] = &["node_modules", "vendor", "target"];

/// Starts listing `dir`'s files; they come through the receiver, which closes when all are there.
pub fn files(dir: PathBuf) -> Receiver<Vec<Item>> {
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new().name("folder-files".into()).spawn(move || {
        let mut out = Batches { tx, batch: Vec::new() };
        if !from_git(&dir, &mut out) {
            walk(&dir, &mut out);
        }
        out.flush();
    });
    rx
}

struct Batches {
    tx: Sender<Vec<Item>>,
    batch: Vec<Item>,
}

impl Batches {
    /// Adds a path; whether the finder still wants them (it closed: stop).
    fn add(&mut self, path: String) -> bool {
        self.batch.push(Item::new(path.clone(), path.clone(), path, ""));
        if self.batch.len() >= BATCH {
            return self.flush();
        }
        true
    }

    fn flush(&mut self) -> bool {
        if self.batch.is_empty() {
            return true;
        }
        self.tx.send(std::mem::take(&mut self.batch)).is_ok()
    }
}

/// The files as git lists them; false when `dir` isn't in a git repository or git can't run (nothing was sent then).
fn from_git(dir: &Path, out: &mut Batches) -> bool {
    let inside = Command::new("git").arg("-C").arg(dir).args(["rev-parse", "--is-inside-work-tree"])
        .stdin(Stdio::null()).stderr(Stdio::null()).output();
    match inside {
        Ok(o) if o.status.success() && String::from_utf8_lossy(&o.stdout).trim() == "true" => {}
        _ => return false,
    }
    let child = Command::new("git").arg("-C").arg(dir).args(["ls-files", "-z", "--cached", "--others", "--exclude-standard"])
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
    let Ok(mut child) = child else { return false };
    let Some(stdout) = child.stdout.take() else { return false };
    let mut reader = BufReader::new(stdout);
    // a conflicted file is in the index more than once
    let mut seen = HashSet::new();
    let mut path = Vec::new();
    let mut any = false;
    loop {
        path.clear();
        match reader.read_until(0, &mut path) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        if path.last() == Some(&0) {
            path.pop();
        }
        if path.is_empty() {
            continue;
        }
        let p = String::from_utf8_lossy(&path).into_owned();
        any = true;
        if seen.insert(p.clone()) && !out.add(p) {
            let _ = child.kill();
            break;
        }
    }
    let ok = child.wait().map(|s| s.success()).unwrap_or(false);
    ok || any
}

/// Every file under `dir`, without hidden folders and the `SKIPPED` ones; symbolic links count as files and aren't
/// followed (a link to a folder above can't loop).
fn walk(dir: &Path, out: &mut Batches) {
    let mut todo = vec![PathBuf::new()];
    while let Some(rel) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(dir.join(&rel)) else { continue };
        let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
        entries.sort_by_key(|e| e.file_name());
        let mut folders = Vec::new();
        for e in entries {
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(kind) = e.file_type() else { continue };
            let path = rel.join(&name);
            if kind.is_dir() {
                if !name.starts_with('.') && !SKIPPED.contains(&name.as_str()) {
                    folders.push(path);
                }
            } else if !out.add(slashed(&path)) {
                return;
            }
        }
        // depth first, in name order
        todo.extend(folders.into_iter().rev());
    }
}

/// A relative path with `/` between its parts, on every system.
fn slashed(p: &Path) -> String {
    p.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/")
}

/// A folder as typed with `~` for the home folder: the whole path (GA-414's project folder question).
pub fn expand(typed: &str) -> String {
    let home = || std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from);
    if typed == "~" {
        return home().map(|h| h.to_string_lossy().into_owned()).unwrap_or_else(|| typed.to_string());
    }
    if let Some(rest) = typed.strip_prefix("~/").or_else(|| typed.strip_prefix("~\\"))
        && let Some(h) = home()
    {
        return h.join(rest).to_string_lossy().into_owned();
    }
    typed.to_string()
}

/// Tab on a folder: the folders in the typed folder whose names start with what follows its last `/`; one completes
/// with a `/` after it, several to what they share. Hidden folders only when what is typed starts with a dot. Nothing
/// matching: as typed.
pub fn complete(typed: &str) -> String {
    let sep = |c: char| c == '/' || (cfg!(windows) && c == '\\');
    let (dir, start) = match typed.rfind(sep) {
        Some(i) => (&typed[..=i], &typed[i + 1..]),
        None => ("", typed),
    };
    let look = if dir.is_empty() { ".".to_string() } else { expand(dir) };
    let Ok(entries) = std::fs::read_dir(&look) else { return typed.to_string() };
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(start) && (start.starts_with('.') || !n.starts_with('.')))
        .collect();
    names.sort();
    match names.as_slice() {
        [] => typed.to_string(),
        [one] => format!("{dir}{one}/"),
        many => {
            let first = &many[0];
            let mut shared = first.len();
            for n in &many[1..] {
                shared = shared.min(first.chars().zip(n.chars()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum());
            }
            format!("{dir}{}", &first[..shared])
        }
    }
}
