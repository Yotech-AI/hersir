//! HT-19: the permission mode you set in Claude Code's own settings for a project, which every agent's run in it gets
//! (`--permission-mode`), and the settings file that stays out of git when a card's worktree gets it.
use std::path::{Path, PathBuf};

use serde_json::Value;

/// The mode of a run when you set none anywhere: file edits never ask.
pub const NO_MODE: &str = "acceptEdits";

/// The local settings file of a folder, relative to it: a new card's worktree gets the linked folder's
/// (`worktree::copy_claude_local`), and git never sees it in the worktree (`worktree::CLAUDE_LOCAL_EXCLUDE`).
pub const LOCAL_SETTINGS: &str = ".claude/settings.local.json";

/// The mode you set, and the file that sets it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundMode {
    pub mode: String,
    pub file: PathBuf,
}

/// Where Claude Code keeps your user settings: the account's own folder when its CLI's environment lines (`cli_env`) set
/// CLAUDE_CONFIG_DIR (a second account), else Hersir's own CLAUDE_CONFIG_DIR, else `<home>/.claude`.
pub fn user_dir(cli_env: &[(String, String)], home: &Path) -> PathBuf {
    cli_env.iter().rev().find(|(k, _)| k == "CLAUDE_CONFIG_DIR").map(|(_, v)| v.clone())
        .or_else(|| std::env::var("CLAUDE_CONFIG_DIR").ok())
        .filter(|d| !d.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".claude"))
}

/// The permission mode you set for the project linked to `folder`: the first `permissions.defaultMode` found
/// - in `folder` itself, then in each folder above it up to your home folder `home` (not that one, nor above it; a folder
///   outside your home up to the root), in each `.claude/settings.local.json` first, then `.claude/settings.json`;
/// - last in your user settings, `settings.json` in `user_dir` (`~/.claude` unless the account has its own).
///
/// A file that isn't there, can't be read, isn't JSON, or whose mode isn't a word of letters (`auto`, `acceptEdits`,
/// `plan`, …) sets none, and the next one is read. None: no mode is set anywhere, and the run gets `NO_MODE`.
pub fn permission_mode(folder: &Path, home: &Path, user_dir: &Path) -> Option<FoundMode> {
    let mut at = Some(folder);
    while let Some(dir) = at {
        if same(dir, home) {
            break;
        }
        for name in ["settings.local.json", "settings.json"] {
            let file = dir.join(".claude").join(name);
            if let Some(mode) = mode_in(&file) {
                return Some(FoundMode { mode, file });
            }
        }
        at = dir.parent();
    }
    let file = user_dir.join("settings.json");
    mode_in(&file).map(|mode| FoundMode { mode, file })
}

/// The `permissions.defaultMode` a Claude Code settings file sets, if it sets one Hersir can pass on.
pub fn mode_in(file: &Path) -> Option<String> {
    let bytes = std::fs::read(file).ok()?;
    let text = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    let v: Value = serde_json::from_slice(text).ok()?;
    let mode = v.get("permissions")?.get("defaultMode")?.as_str()?.trim();
    // A word only: anything else could be read as another option of Claude Code's (CWE-88).
    (!mode.is_empty() && mode.len() <= 40 && mode.chars().all(|c| c.is_ascii_alphabetic())).then(|| mode.to_string())
}

/// Whether two paths name the same folder, as written or once resolved (a link, `..`, a slash at the end).
fn same(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}
