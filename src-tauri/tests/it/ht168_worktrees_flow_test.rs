//! HT-168 QA: worktree clean-up frees space in practice. A finished card's worktree with nothing uncommitted but agents'
//! scratch (`worktree::SCRATCH`) or a change of a file's mode alone goes, by Hersir's own pass and by Remove all finished,
//! and is taken over at the cap; one with a real change, or an untracked file outside the list, stays, and Settings →
//! Data lists only the files that keep it. Remove anyway is only for a branch whose commits are all on a remote, and its
//! stash holds the listed files, not the scratch. Scratch repositories and the fake Claude Code only.
// Linux and macOS only: these tests run shell scripts as fake programs, which Windows can't start.
#![cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use gizai_core::ids::now_ms;
use gizai_lib::worktrees;

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude.sh");

fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git").args(["-c", "user.email=t@t", "-c", "user.name=t"]).args(args).current_dir(dir).output().unwrap();
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8(o.stdout).unwrap().trim().to_string()
}

/// A main checkout with an executable test script and a readme, ignoring `.env` and `target/`.
fn git_repo(dir: &Path) -> PathBuf {
    let repo = dir.join("repo");
    std::fs::create_dir_all(repo.join("scripts")).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    std::fs::write(repo.join(".gitignore"), ".env\ntarget/\n").unwrap();
    std::fs::write(repo.join("readme.md"), "Kade\n").unwrap();
    std::fs::write(repo.join("scripts/test.sh"), "#!/bin/sh\necho ok\n").unwrap();
    std::fs::set_permissions(repo.join("scripts/test.sh"), std::fs::Permissions::from_mode(0o755)).unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "init"]);
    repo
}

fn state_id(st: &gizai_lib::AppState, category: &str) -> String {
    let team_id = gizai_core::team::list(&st.db).unwrap()[0].id.clone();
    gizai_core::team::get(&st.db, &team_id).unwrap().states.into_iter().find(|s| s.category == category).unwrap().id
}

fn move_to(st: &gizai_lib::AppState, task: &str, category: &str) {
    gizai_core::tasks::move_to(&st.db, &st.you_id, task, &state_id(st, category), "").unwrap();
}

fn identifier(st: &gizai_lib::AppState, task: &str) -> String { gizai_core::tasks::get(&st.db, task).unwrap().identifier }
fn branch(st: &gizai_lib::AppState, task: &str) -> String { gizai_core::tasks::get(&st.db, task).unwrap().branch.unwrap() }
fn worktree_dir(st: &gizai_lib::AppState, task: &str) -> PathBuf { st.data_dir.join("worktrees").join("KADE").join(identifier(st, task)) }

fn cleanups(st: &gizai_lib::AppState, task: &str) -> Vec<String> {
    gizai_core::tasks::activity(&st.db, task).unwrap().into_iter()
        .filter_map(|e| e.diff.get("cleanup").and_then(|c| c.as_str()).map(String::from)).collect()
}

/// `n` cards of project KADE that each ran once (a worktree and a branch, nothing committed), in Testing.
async fn worked(st: &gizai_lib::AppState, repo: &Path, n: usize) -> Vec<String> {
    let ids: Vec<String> = (0..n).map(|_| gizai_lib::test_task(st, repo.to_str().unwrap(), "backend")).collect();
    gizai_core::columns::set_column(&st.db, &st.you_id, &state_id(st, "ready"),
        gizai_core::columns::ColumnInput { auto: Some(false), ..Default::default() }).unwrap();
    for t in &ids {
        let s = gizai_lib::runs::run_once(st, t, None, Some(FAKE.into())).await.unwrap();
        assert_eq!(s.status, "succeeded");
    }
    ids
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// What the agents left in the worktrees of 21 Dec.
fn leave_scratch(wt: &Path) {
    for f in [".qa-fix10.json", ".qa-full-suite-1.txt", ".gizai-tmp-run1.txt", ".gizai-tmp-suite.txt", "tsconfig.tsbuildinfo",
              ".qa-shots/board.png", "qa-screenshots-APPI-8/one.png", ".playwright-mcp/page.png", "docs/.qa-notes.txt"] {
        write(&wt.join(f), "scratch\n");
    }
}

fn lose_mode(wt: &Path) {
    std::fs::set_permissions(wt.join("scripts/test.sh"), std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(git(wt, &["status", "--porcelain", "--untracked-files=no"]).ends_with("M scripts/test.sh"), "git sees 100755 → 100644");
}

fn wait_for_removal(st: &gizai_lib::AppState) -> worktrees::RemovalJob {
    let until = std::time::Instant::now() + Duration::from_secs(60);
    loop {
        let j = worktrees::removal(st).expect("a removal");
        if !j.running {
            return j;
        }
        assert!(std::time::Instant::now() < until, "the removal never ended: {j:?}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[tokio::test]
async fn hersirs_pass_removes_a_worktree_with_only_mode_changes_or_only_scratch_and_keeps_real_work() {
    let tmp = real_tempdir();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    let ids = worked(&st, &repo, 5).await;
    let (mode, scratch, both, real, unlisted) = (&ids[0], &ids[1], &ids[2], &ids[3], &ids[4]);
    lose_mode(&worktree_dir(&st, mode));
    leave_scratch(&worktree_dir(&st, scratch));
    leave_scratch(&worktree_dir(&st, both));
    lose_mode(&worktree_dir(&st, both));
    leave_scratch(&worktree_dir(&st, real));
    write(&worktree_dir(&st, real).join("readme.md"), "Kade, half done\n");
    leave_scratch(&worktree_dir(&st, unlisted));
    write(&worktree_dir(&st, unlisted).join("memory-sizes.sql"), "select 1;\n");
    for t in &ids {
        move_to(&st, t, "done");
    }

    let out = worktrees::sweep(&st, now_ms());
    let mut removed: Vec<&str> = out.iter().filter(|r| r.removed).map(|r| r.task_id.as_str()).collect();
    removed.sort();
    let mut want = vec![mode.as_str(), scratch.as_str(), both.as_str()];
    want.sort();
    assert_eq!(removed, want, "{out:?}");
    for t in [mode, scratch, both] {
        assert!(!worktree_dir(&st, t).exists(), "{} is gone", identifier(&st, t));
        assert_eq!(cleanups(&st, t), [format!("removed its worktree and deleted branch {} after it went to Done", branch(&st, t))]);
    }
    for t in [real, unlisted] {
        assert!(worktree_dir(&st, t).is_dir(), "{} stays", identifier(&st, t));
        assert_eq!(cleanups(&st, t), ["kept its worktree: it has uncommitted changes"]);
    }
    assert!(worktree_dir(&st, real).join(".qa-fix10.json").is_file(), "a worktree that stays keeps its scratch as it was");
    assert_eq!(std::fs::read_to_string(worktree_dir(&st, real).join("readme.md")).unwrap(), "Kade, half done\n");
}

#[tokio::test]
async fn settings_data_lists_only_the_files_that_keep_a_worktree_and_remove_all_finished_takes_the_rest() {
    let tmp = real_tempdir();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    let ids = worked(&st, &repo, 4).await;
    let (scratch, mode, real, many) = (&ids[0], &ids[1], &ids[2], &ids[3]);
    leave_scratch(&worktree_dir(&st, scratch));
    lose_mode(&worktree_dir(&st, mode));
    leave_scratch(&worktree_dir(&st, real));
    lose_mode(&worktree_dir(&st, real));
    write(&worktree_dir(&st, real).join("readme.md"), "Kade, half done\n");
    leave_scratch(&worktree_dir(&st, many));
    for i in 0..12 {
        write(&worktree_dir(&st, many).join(format!("note-{i:02}.md")), "real\n");
    }
    for t in &ids {
        move_to(&st, t, "done");
    }

    let list = worktrees::list(&st).unwrap();
    let row = |t: &str| list.iter().find(|w| w.task_id == t).unwrap().clone();
    for t in [scratch, mode] {
        assert_eq!((row(t).uncommitted, row(t).changes.len()), (0, 0), "{:?}", row(t));
    }
    let r = row(real);
    assert_eq!(r.uncommitted, 1, "{r:?}");
    assert_eq!(r.changes.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["readme.md"], "only the real file, not the scratch or the mode");
    let m = row(many);
    assert_eq!((m.uncommitted, m.changes.len()), (12, worktrees::SHOWN_CHANGES), "the first few; the page says how many more");
    assert!(m.changes.iter().all(|f| f.path.starts_with("note-")), "{m:?}");

    // Remove all finished: never Remove anyway
    worktrees::start_removal(&st, ids.clone(), false).unwrap();
    let j = wait_for_removal(&st);
    assert!(!j.anyway, "{j:?}");
    let by = |id: &str| j.results.iter().find(|r| r.task_id == id).unwrap().clone();
    assert!(by(scratch).removed && by(mode).removed, "{j:?}");
    assert!(!by(real).removed && by(real).note.contains("it has uncommitted changes"), "{:?}", by(real));
    assert!(!by(many).removed, "{:?}", by(many));
    assert!(by(scratch).bytes > 0, "the freed space is counted");
    assert!(!worktree_dir(&st, scratch).exists() && !worktree_dir(&st, mode).exists());
    assert!(worktree_dir(&st, real).join("readme.md").is_file() && worktree_dir(&st, many).join("note-00.md").is_file());
    assert_eq!(git(&repo, &["stash", "list"]), "", "nothing went into the stash");
}

#[tokio::test]
async fn unpushed_commits_keep_the_worktree_with_no_remove_anyway_and_once_pushed_remove_anyway_stashes_only_the_listed_files() {
    let tmp = real_tempdir();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    let bare = tmp.path().join("origin.git");
    git(tmp.path(), &["init", "-q", "--bare", bare.to_str().unwrap()]);
    git(&repo, &["remote", "add", "origin", bare.to_str().unwrap()]);
    let ids = worked(&st, &repo, 1).await;
    let a = &ids[0];
    let (wt, b, id) = (worktree_dir(&st, a), branch(&st, a), identifier(&st, a));
    write(&wt.join("feature.rs"), "pub fn f() {}\n");
    git(&wt, &["add", "feature.rs"]);
    git(&wt, &["commit", "-q", "-m", "the card's own work"]);
    leave_scratch(&wt);
    write(&wt.join("notes.md"), "unsaved\n");
    move_to(&st, a, "done");

    // Settings → Data: the row counts the commit, so the page offers no Remove anyway
    let row = worktrees::list(&st).unwrap().into_iter().find(|w| &w.task_id == a).unwrap();
    assert_eq!((row.uncommitted, row.unpushed), (1, 1), "{row:?}");
    assert_eq!(row.changes[0].path, "notes.md");
    // Remove anyway is refused before anything is stashed or deleted
    worktrees::start_removal(&st, vec![a.clone()], true).unwrap();
    let j = wait_for_removal(&st);
    assert!(j.anyway && !j.results[0].removed, "{j:?}");
    assert_eq!(j.results[0].note, format!("kept its worktree: branch {b} has 1 commit that is on neither main nor a remote"));
    assert!(wt.join("notes.md").is_file() && wt.join(".qa-fix10.json").is_file(), "nothing was touched");
    assert_eq!(git(&repo, &["stash", "list"]), "");
    // Hersir's own pass and Remove all finished keep it too
    assert!(worktrees::sweep(&st, now_ms()).iter().all(|r| !r.removed));
    assert!(wt.is_dir());

    // pushed: the row has no unpushed commits, and Remove anyway stashes the real file only; the scratch is deleted
    git(&wt, &["push", "-q", "origin", &b]);
    let row = worktrees::list(&st).unwrap().into_iter().find(|w| &w.task_id == a).unwrap();
    assert_eq!((row.uncommitted, row.unpushed), (1, 0), "{row:?}");
    let r = worktrees::remove_anyway(&st, a).unwrap();
    assert!(r.removed, "{r:?}");
    assert!(r.note.starts_with(&format!("put its 1 uncommitted change in git's stash as \"{id} leftover, removed in Settings\"")), "{}", r.note);
    assert!(!wt.exists());
    let stashed = git(&repo, &["show", "--name-only", "--format=", "stash@{0}^3"]);
    assert_eq!(stashed, "notes.md", "the stash holds the file Settings → Data named, not the scratch");
    assert!(git(&repo, &["branch", "--list", &b]).contains(&b), "the branch stays with its commit");
}

#[tokio::test]
async fn at_the_cap_a_new_card_takes_over_a_finished_worktree_with_only_scratch_and_mode_changes_without_them() {
    let tmp = real_tempdir();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    gizai_core::worktrees::save_limits(&st.db, &gizai_core::worktrees::Limits { idle_days: 14, cap: 1 }).unwrap();
    let ids = worked(&st, &repo, 1).await;
    let old = worktree_dir(&st, &ids[0]);
    leave_scratch(&old);
    lose_mode(&old);
    move_to(&st, &ids[0], "done");

    let n = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    gizai_lib::runs::run_once(&st, &n, None, Some(FAKE.into())).await.unwrap();
    let new = worktree_dir(&st, &n);
    assert!(!old.exists() && new.is_dir(), "taken over");
    for f in [".qa-fix10.json", ".qa-shots", "qa-screenshots-APPI-8", ".playwright-mcp", "tsconfig.tsbuildinfo", "docs"] {
        assert!(!new.join(f).exists(), "{f} didn't come along");
    }
    assert_eq!(std::fs::metadata(new.join("scripts/test.sh")).unwrap().permissions().mode() & 0o111, 0o111, "the mode is back");
}

/// A temp folder by its real path, the way git and Hersir report it (macOS's /var is /private/var).
fn real_tempdir() -> tempfile::TempDir {
    let base = std::env::temp_dir().canonicalize().unwrap();
    tempfile::tempdir_in(base).unwrap()
}
