//! HT-162 QA: what HT-116 left. Before a worktree goes (Hersir's own pass, Remove, Remove anyway), each file of the
//! project's copy list (project form → New worktrees, such as .env) that differs from the main checkout's is saved in
//! `<data>/worktree-leftovers/<KEY>/<identifier>/<path>`, and the card's activity says so once, before the removal's own
//! line. The same file, a missing one and a symlink save nothing; a file that can't be saved keeps the worktree. Settings →
//! Data's removal can be stopped: it ends after the worktree it is on, none is half removed, and the ones after it stay.
//! Scratch repositories and the fake Claude Code only.
// Linux and macOS only: these tests run shell scripts as fake programs, which Windows can't start.
#![cfg(unix)]
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use gizai_core::ids::now_ms;
use gizai_lib::worktrees;

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude.sh");

fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git").args(args).current_dir(dir).output().unwrap();
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8(o.stdout).unwrap().trim().to_string()
}

/// A main checkout that ignores build output, .env and config/local.json.
fn git_repo(dir: &Path) -> PathBuf {
    let repo = dir.join("repo");
    std::fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    std::fs::write(repo.join(".gitignore"), ".env\ntarget/\nconfig/local.json\nnode_modules/\n").unwrap();
    git(&repo, &["add", ".gitignore"]);
    git(&repo, &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "-m", "init"]);
    repo
}

fn state_id(st: &gizai_lib::AppState, category: &str) -> String {
    let team_id = gizai_core::team::list(&st.db).unwrap()[0].id.clone();
    gizai_core::team::get(&st.db, &team_id).unwrap().states.into_iter().find(|s| s.category == category).unwrap().id
}

fn move_to(st: &gizai_lib::AppState, task: &str, category: &str) {
    gizai_core::tasks::move_to(&st.db, &st.you_id, task, &state_id(st, category), "").unwrap();
}

fn manual_todo(st: &gizai_lib::AppState) {
    gizai_core::columns::set_column(&st.db, &st.you_id, &state_id(st, "ready"),
        gizai_core::columns::ColumnInput { auto: Some(false), ..Default::default() }).unwrap();
}

fn identifier(st: &gizai_lib::AppState, task: &str) -> String { gizai_core::tasks::get(&st.db, task).unwrap().identifier }
fn worktree_dir(st: &gizai_lib::AppState, task: &str) -> PathBuf { st.data_dir.join("worktrees").join("KADE").join(identifier(st, task)) }
fn leftovers(st: &gizai_lib::AppState, task: &str) -> PathBuf { st.data_dir.join("worktree-leftovers").join("KADE").join(identifier(st, task)) }

fn worktrees_of(st: &gizai_lib::AppState, repo: &Path) -> Vec<String> {
    let base = st.data_dir.join("worktrees").join("KADE");
    git(repo, &["worktree", "list", "--porcelain"]).lines().filter_map(|l| l.strip_prefix("worktree "))
        .filter(|p| Path::new(p).starts_with(&base)).map(String::from).collect()
}

/// The clean-up lines in the card's activity, oldest first.
fn cleanups(st: &gizai_lib::AppState, task: &str) -> Vec<String> {
    gizai_core::tasks::activity(&st.db, task).unwrap().into_iter()
        .filter_map(|e| e.diff.get("cleanup").and_then(|c| c.as_str()).map(String::from)).collect()
}

/// `n` cards of project KADE that each ran once, in Testing.
async fn worked(st: &gizai_lib::AppState, repo: &Path, n: usize) -> Vec<String> {
    let ids: Vec<String> = (0..n).map(|_| gizai_lib::test_task(st, repo.to_str().unwrap(), "backend")).collect();
    manual_todo(st);
    for t in &ids {
        let s = gizai_lib::runs::run_once(st, t, None, Some(FAKE.into())).await.unwrap();
        assert_eq!(s.status, "succeeded");
    }
    ids
}

/// The project's copy list (project form → New worktrees → Copy from the main checkout).
fn copy_list(st: &gizai_lib::AppState, copy: &[&str]) {
    let p = gizai_core::projects::list(&st.db).unwrap().into_iter().find(|p| p.key == "KADE").unwrap();
    gizai_core::projects::update(&st.db, &st.you_id, &p.id, gizai_core::model::ProjectInput { name: p.name.clone(), key: p.key.clone(),
        repo_path: p.repo_path.clone(),
        worktree_copy: Some(copy.iter().map(|s| s.to_string()).collect()), ..Default::default() }).unwrap();
    assert_eq!(gizai_core::projects::get(&st.db, &p.id).unwrap().worktree_copy, copy);
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn saved_line(paths: &str, dir: &Path) -> String { format!("saved {paths}, which differed from the main checkout, in {}", dir.display()) }

fn wait_for_removal(st: &gizai_lib::AppState) -> worktrees::RemovalJob {
    let until = std::time::Instant::now() + Duration::from_secs(120);
    loop {
        let j = worktrees::removal(st).expect("a removal");
        if !j.running {
            return j;
        }
        assert!(std::time::Instant::now() < until, "the removal never ended: {j:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

// ---- a copied path the worktree changed is saved before it goes ----

#[tokio::test]
async fn hersirs_pass_saves_a_changed_copied_file_says_so_once_and_the_same_missing_or_linked_ones_save_nothing() {
    let tmp = real_tempdir();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    let ids = worked(&st, &repo, 4).await;
    let (changed, same, missing, linked) = (&ids[0], &ids[1], &ids[2], &ids[3]);
    copy_list(&st, &[".env", "config/local.json", "node_modules/"]);
    write(&repo.join(".env"), "APP_KEY=main\n");
    write(&repo.join("config/local.json"), "{\"debug\": false}\n");
    write(&repo.join("node_modules/pkg/index.js"), "main\n");
    // a card that changed its .env and config/local.json (and node_modules/, a folder, which isn't compared)
    write(&worktree_dir(&st, changed).join(".env"), "APP_KEY=main\nSTRIPE_KEY=sk_test_card\n");
    write(&worktree_dir(&st, changed).join("config/local.json"), "{\"debug\": true}\n");
    write(&worktree_dir(&st, changed).join("node_modules/pkg/index.js"), "changed\n");
    // the same as main
    write(&worktree_dir(&st, same).join(".env"), "APP_KEY=main\n");
    write(&worktree_dir(&st, same).join("config/local.json"), "{\"debug\": false}\n");
    // missing: nothing copied in the worktree
    // a link to a file elsewhere, which is never followed
    let secret = tmp.path().join("elsewhere/.env");
    write(&secret, "SECRET=not-the-worktrees\n");
    std::os::unix::fs::symlink(&secret, worktree_dir(&st, linked).join(".env")).unwrap();
    for t in &ids {
        move_to(&st, t, "done");
    }

    let out = worktrees::sweep(&st, now_ms());
    assert_eq!(out.iter().filter(|r| r.removed).count(), 4, "{out:?}");
    assert!(ids.iter().all(|t| !worktree_dir(&st, t).exists()));

    let dir = leftovers(&st, changed);
    assert_eq!(dir, st.data_dir.join("worktree-leftovers/KADE").join(identifier(&st, changed)));
    assert_eq!(std::fs::read_to_string(dir.join(".env")).unwrap(), "APP_KEY=main\nSTRIPE_KEY=sk_test_card\n");
    assert_eq!(std::fs::read_to_string(dir.join("config/local.json")).unwrap(), "{\"debug\": true}\n");
    assert!(!dir.join("node_modules").exists(), "a copied folder isn't compared or saved");
    let c = cleanups(&st, changed);
    assert_eq!(c.len(), 2, "{c:?}");
    assert_eq!(c[0], saved_line(".env and config/local.json", &dir), "the saved line comes before the removal's own");
    assert!(c[1].starts_with("removed its worktree"), "{c:?}");
    // the main checkout's files are only read
    assert_eq!(std::fs::read_to_string(repo.join(".env")).unwrap(), "APP_KEY=main\n");
    // the folder with saved secrets is yours only
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(st.data_dir.join("worktree-leftovers")).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700, "{mode:o}");
    }

    for t in [same, missing, linked] {
        assert!(!leftovers(&st, t).exists(), "{} saved nothing", identifier(&st, t));
        let c = cleanups(&st, t);
        assert!(c.len() == 1 && c[0].starts_with("removed its worktree"), "{c:?}");
    }
    assert_eq!(std::fs::read_to_string(&secret).unwrap(), "SECRET=not-the-worktrees\n", "the link's file is left alone");

    // the next pass has nothing left, and says nothing more
    assert!(worktrees::sweep(&st, now_ms()).is_empty());
    assert_eq!(cleanups(&st, changed).len(), 2);
}

#[tokio::test]
async fn a_worktree_that_stays_by_the_keep_rules_says_nothing_about_saving_and_settings_data_remove_saves_it() {
    let tmp = real_tempdir();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    let ids = worked(&st, &repo, 2).await;
    let (dirty, clean) = (&ids[0], &ids[1]);
    copy_list(&st, &[".env"]);
    write(&repo.join(".env"), "A=main\n");
    write(&worktree_dir(&st, dirty).join(".env"), "A=dirty card\n");
    write(&worktree_dir(&st, dirty).join("draft.md"), "unsaved\n");
    write(&worktree_dir(&st, clean).join(".env"), "A=clean card\n");
    for t in &ids {
        move_to(&st, t, "done");
    }

    // Hersir's pass keeps the one with uncommitted changes, and doesn't say it saved anything
    let out = worktrees::sweep(&st, now_ms());
    assert!(out.iter().any(|r| &r.task_id == clean && r.removed), "{out:?}");
    assert!(worktree_dir(&st, dirty).is_dir());
    assert_eq!(cleanups(&st, dirty), ["kept its worktree: it has uncommitted changes"]);
    assert_eq!(cleanups(&st, clean)[0], saved_line(".env", &leftovers(&st, clean)));
    assert_eq!(std::fs::read_to_string(leftovers(&st, clean).join(".env")).unwrap(), "A=clean card\n");

    // Remove (not anyway) in Settings → Data keeps it too
    worktrees::start_removal(&st, vec![dirty.clone()], false).unwrap();
    let j = wait_for_removal(&st);
    assert!(!j.results[0].removed, "{j:?}");
    assert!(!cleanups(&st, dirty).iter().any(|l| l.starts_with("saved ")), "{:?}", cleanups(&st, dirty));

    // Remove anyway: the .env is saved before the stash and the removal, and its line comes first
    worktrees::start_removal(&st, vec![dirty.clone()], true).unwrap();
    let j = wait_for_removal(&st);
    assert!(j.results[0].removed, "{j:?}");
    assert!(!worktree_dir(&st, dirty).exists());
    assert_eq!(std::fs::read_to_string(leftovers(&st, dirty).join(".env")).unwrap(), "A=dirty card\n");
    let c = cleanups(&st, dirty);
    let at = c.iter().position(|l| l == &saved_line(".env", &leftovers(&st, dirty))).expect("the saved line");
    assert!(c[at + 1].contains("removed its worktree") && c[at + 1].ends_with("in Settings → Data"), "{c:?}");
    assert_eq!(c.iter().filter(|l| l.starts_with("saved ")).count(), 1, "once: {c:?}");
    assert!(git(&repo, &["stash", "list", "--format=%gs"]).contains(&format!("{} leftover, removed in Settings", identifier(&st, dirty))));
}

#[tokio::test]
async fn a_changed_copied_file_that_cant_be_saved_keeps_the_worktree_and_says_why() {
    let tmp = real_tempdir();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    let ids = worked(&st, &repo, 1).await;
    let t = &ids[0];
    copy_list(&st, &[".env"]);
    write(&repo.join(".env"), "A=main\n");
    write(&worktree_dir(&st, t).join(".env"), "A=card\n");
    // a file where the card's leftovers folder has to go
    let dir = leftovers(&st, t);
    write(&dir, "in the way\n");

    worktrees::start_removal(&st, vec![t.clone()], false).unwrap();
    let j = wait_for_removal(&st);
    assert!(!j.results[0].removed, "{j:?}");
    let note = &j.results[0].note;
    assert!(note.starts_with(&format!("kept its worktree: Hersir couldn't save .env, which differs from the main checkout, in {} (",
                                      dir.display())), "{note}");
    assert_eq!(std::fs::read_to_string(worktree_dir(&st, t).join(".env")).unwrap(), "A=card\n", "nothing is lost");
    assert!(cleanups(&st, t).iter().any(|l| l.starts_with("kept its worktree: Hersir couldn't save .env")), "{:?}", cleanups(&st, t));
    assert!(!cleanups(&st, t).iter().any(|l| l.starts_with("saved ")));

    // once the way is clear it goes, with the .env saved
    std::fs::remove_file(&dir).unwrap();
    worktrees::start_removal(&st, vec![t.clone()], false).unwrap();
    assert!(wait_for_removal(&st).results[0].removed);
    assert_eq!(std::fs::read_to_string(dir.join(".env")).unwrap(), "A=card\n");
}

// ---- Stop on Settings → Data's removal ----

#[tokio::test]
async fn stop_ends_the_removal_after_the_worktree_it_is_on_and_none_is_half_removed() {
    let tmp = real_tempdir();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    let ids = worked(&st, &repo, 5).await;
    assert!(worktrees::cancel_removal(&st).is_none(), "nothing to stop before the first");
    // the first one takes a while to remove, so Stop comes while it is on it
    let target = worktree_dir(&st, &ids[0]).join("target");
    std::fs::create_dir_all(&target).unwrap();
    for i in 0..3000 {
        std::fs::write(target.join(format!("f{i}.o")), b"x").unwrap();
    }

    let started = worktrees::start_removal(&st, ids.clone(), false).unwrap();
    assert!(started.running && !started.stopped);
    // Stop while it is on a worktree
    let until = std::time::Instant::now() + Duration::from_secs(30);
    while worktrees::removal(&st).unwrap().current.is_none() {
        assert!(std::time::Instant::now() < until, "it never got to a worktree");
        std::thread::sleep(Duration::from_millis(1));
    }
    let now = worktrees::cancel_removal(&st).expect("the removal");
    assert!(now.stopped, "Stop shows at once: {now:?}");
    assert!(worktrees::start_removal(&st, ids.clone(), false).is_err(), "still refused while it finishes");
    let j = wait_for_removal(&st);
    assert!(j.stopped, "{j:?}");
    assert!(j.done >= 1 && j.done < j.total, "it finished the one it was on and ended before the rest: {j:?}");
    assert_eq!(j.results.len(), j.done, "a result for each one it got to, none for the rest");
    assert_eq!(j.current, None);
    let listed = worktrees_of(&st, &repo);
    for (i, t) in ids.iter().enumerate() {
        let wt = worktree_dir(&st, t);
        let known = listed.contains(&wt.to_string_lossy().to_string());
        if i < j.done {
            assert!(j.results[i].removed && !wt.exists() && !known, "{} went whole: {:?}", identifier(&st, t), j.results[i]);
        } else {
            // untouched: git still knows it, and its files are there
            assert!(wt.join(".gitignore").is_file() && known, "{} stayed whole", identifier(&st, t));
            assert!(cleanups(&st, t).is_empty(), "{:?}", cleanups(&st, t));
        }
    }
    assert_eq!(j.removed, j.done);

    // Stop after it ended changes nothing
    let after = worktrees::cancel_removal(&st).unwrap();
    assert_eq!(after, j);

    // a new removal starts without Stop, and takes the rest
    let rest: Vec<String> = ids[j.done..].to_vec();
    let again = worktrees::start_removal(&st, rest.clone(), false).unwrap();
    assert!(!again.stopped);
    let j2 = wait_for_removal(&st);
    assert!(!j2.stopped && j2.done == rest.len() && j2.removed == rest.len(), "{j2:?}");
    assert!(worktrees_of(&st, &repo).is_empty());
}

#[test]
fn cancel_worktree_removal_is_host_only() {
    use gizai_lib::remote::dispatch;
    assert!(dispatch::HOST_ONLY.contains(&"cancel_worktree_removal"));
    assert!(!dispatch::ALLOWED.contains(&"cancel_worktree_removal"));
}

/// A temp folder by its real path, the way git and Hersir report it (macOS's /var is /private/var).
fn real_tempdir() -> tempfile::TempDir {
    let base = std::env::temp_dir().canonicalize().unwrap();
    tempfile::tempdir_in(base).unwrap()
}
