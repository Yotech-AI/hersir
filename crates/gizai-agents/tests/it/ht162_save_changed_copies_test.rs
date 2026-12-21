//! HT-162 QA: before a worktree goes, the project's copied paths (the list `prepare` copies from the main checkout, such
//! as .env) that differ in the worktree are saved (`prepare::save_changed_copies`): files only, in the list's order, each
//! at its own path under the folder it is given. The same file, a missing one, a copied folder and anything reached through
//! a symlink save nothing. An unsafe entry ("../x", ".git/config") is never read. A save that was there already is replaced
//! when it differs and left alone when it is the same. And the copy into a new worktree still works (Linux: `cp -a
//! --reflink=auto`; on CI's macOS the APFS clone `cp -a -c`).
//! Scratch folders in a temp folder only.
use gizai_agents::prepare::{self, Prepare};
use std::path::{Path, PathBuf};

fn list(entries: &[&str]) -> Vec<String> { entries.iter().map(|s| s.to_string()).collect() }

/// A main checkout and a worktree beside it (plain folders: `save_changed_copies` only compares files), and where saves go.
fn folders(tmp: &Path) -> (PathBuf, PathBuf, PathBuf) {
    let (main, wt, to) = (tmp.join("main"), tmp.join("wt"), tmp.join("data/worktree-leftovers/KADE/KADE-1"));
    std::fs::create_dir_all(&main).unwrap();
    std::fs::create_dir_all(&wt).unwrap();
    (main, wt, to)
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn copy_path_reads_an_entry_as_copy_in_copies_it_and_refuses_unsafe_ones() {
    assert_eq!(prepare::copy_path(".env"), Some(".env"));
    assert_eq!(prepare::copy_path(" ./config/local.json "), Some("config/local.json"));
    assert_eq!(prepare::copy_path("node_modules/"), Some("node_modules"));
    for bad in ["", "  ", "/", "/etc/hostname", "../outside.txt", "a/../../b", ".git/config", "sub/.git"] {
        assert_eq!(prepare::copy_path(bad), None, "{bad:?}");
    }
}

#[test]
fn a_changed_file_is_saved_at_its_path_and_the_same_or_missing_ones_save_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let (main, wt, to) = folders(tmp.path());
    write(&main.join(".env"), "APP_KEY=main\n");
    write(&wt.join(".env"), "APP_KEY=changed-in-the-card\n");
    write(&main.join("config/local.json"), "{\"debug\": false}\n");
    write(&wt.join("config/local.json"), "{\"debug\": true}\n");
    write(&main.join(".env.testing"), "SAME=1\n");
    write(&wt.join(".env.testing"), "SAME=1\n");
    write(&main.join("missing-in-wt.ini"), "x=1\n");
    // the same length, other bytes
    write(&main.join("same-size.txt"), "aaaa\n");
    write(&wt.join("same-size.txt"), "aaab\n");

    let copy = list(&["config/local.json", ".env", ".env.testing", "missing-in-wt.ini", "./.env", "same-size.txt"]);
    let saved = prepare::save_changed_copies(&main, &wt, &copy, &to).unwrap();
    assert_eq!(saved, ["config/local.json", ".env", "same-size.txt"], "in the list's order, each once");
    assert_eq!(std::fs::read_to_string(to.join(".env")).unwrap(), "APP_KEY=changed-in-the-card\n");
    assert_eq!(std::fs::read_to_string(to.join("config/local.json")).unwrap(), "{\"debug\": true}\n", "a nested file gets its folders");
    assert_eq!(std::fs::read_to_string(to.join("same-size.txt")).unwrap(), "aaab\n");
    assert!(!to.join(".env.testing").exists(), "the same file saves nothing");
    assert!(!to.join("missing-in-wt.ini").exists(), "a file the worktree doesn't have saves nothing");
    // main's files are only read
    assert_eq!(std::fs::read_to_string(main.join(".env")).unwrap(), "APP_KEY=main\n");
    assert_eq!(std::fs::read_to_string(wt.join(".env")).unwrap(), "APP_KEY=changed-in-the-card\n");
}

#[test]
fn nothing_differs_nothing_is_made() {
    let tmp = tempfile::tempdir().unwrap();
    let (main, wt, to) = folders(tmp.path());
    write(&main.join(".env"), "A=1\n");
    write(&wt.join(".env"), "A=1\n");
    assert_eq!(prepare::save_changed_copies(&main, &wt, &list(&[".env", "vendor/", "missing"]), &to).unwrap(), Vec::<String>::new());
    assert!(!to.exists(), "no folder for nothing");
    assert_eq!(prepare::save_changed_copies(&main, &wt, &[], &to).unwrap(), Vec::<String>::new());
}

#[test]
fn a_file_the_main_checkout_no_longer_has_is_saved() {
    let tmp = tempfile::tempdir().unwrap();
    let (main, wt, to) = folders(tmp.path());
    write(&wt.join(".env"), "ONLY_HERE=1\n");
    assert_eq!(prepare::save_changed_copies(&main, &wt, &list(&[".env"]), &to).unwrap(), [".env"]);
    assert_eq!(std::fs::read_to_string(to.join(".env")).unwrap(), "ONLY_HERE=1\n");
}

#[test]
fn copied_folders_are_not_compared() {
    let tmp = tempfile::tempdir().unwrap();
    let (main, wt, to) = folders(tmp.path());
    write(&main.join("node_modules/pkg/index.js"), "main\n");
    write(&wt.join("node_modules/pkg/index.js"), "changed\n");
    write(&wt.join("vendor/autoload.php"), "<?php\n");
    assert_eq!(prepare::save_changed_copies(&main, &wt, &list(&["node_modules/", "vendor/"]), &to).unwrap(), Vec::<String>::new());
    assert!(!to.exists());
}

#[test]
fn unsafe_entries_are_never_read() {
    let tmp = tempfile::tempdir().unwrap();
    let (main, wt, to) = folders(tmp.path());
    write(&tmp.path().join("outside.txt"), "not yours\n");
    write(&wt.join(".git/config"), "[core]\n");
    let saved = prepare::save_changed_copies(&main, &wt, &list(&["../outside.txt", ".git/config", "/etc/hostname", ""]), &to).unwrap();
    assert_eq!(saved, Vec::<String>::new());
    assert!(!to.exists());
}

#[test]
fn an_earlier_save_is_replaced_when_it_differs_and_left_alone_when_it_is_the_same() {
    let tmp = tempfile::tempdir().unwrap();
    let (main, wt, to) = folders(tmp.path());
    write(&main.join(".env"), "A=main\n");
    write(&wt.join(".env"), "A=first\n");
    assert_eq!(prepare::save_changed_copies(&main, &wt, &list(&[".env"]), &to).unwrap(), [".env"]);

    // a worktree that stayed is tried again: the same save isn't written again, but it is still reported
    let before = std::fs::metadata(to.join(".env")).unwrap().modified().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    assert_eq!(prepare::save_changed_copies(&main, &wt, &list(&[".env"]), &to).unwrap(), [".env"]);
    assert_eq!(std::fs::metadata(to.join(".env")).unwrap().modified().unwrap(), before, "the same save isn't copied again");

    write(&wt.join(".env"), "A=second, longer\n");
    assert_eq!(prepare::save_changed_copies(&main, &wt, &list(&[".env"]), &to).unwrap(), [".env"]);
    assert_eq!(std::fs::read_to_string(to.join(".env")).unwrap(), "A=second, longer\n", "the newer one replaces it");
}

#[test]
fn a_save_that_fails_names_the_path_and_keeps_what_it_saved_before() {
    let tmp = tempfile::tempdir().unwrap();
    let (main, wt, to) = folders(tmp.path());
    write(&main.join(".env"), "A=main\n");
    write(&wt.join(".env"), "A=changed\n");
    write(&main.join("config/app.ini"), "x=1\n");
    write(&wt.join("config/app.ini"), "x=2\n");
    // a file where its folder has to go
    write(&to.join("config"), "in the way\n");
    let err = prepare::save_changed_copies(&main, &wt, &list(&[".env", "config/app.ini"]), &to).unwrap_err();
    assert_eq!(err.0, "config/app.ini");
    assert!(!err.1.is_empty());
    assert_eq!(std::fs::read_to_string(to.join(".env")).unwrap(), "A=changed\n", "what it saved before that stays");
}

#[cfg(unix)]
#[test]
fn a_symlinked_copied_path_is_never_followed() {
    use std::os::unix::fs::symlink;
    let tmp = tempfile::tempdir().unwrap();
    let (main, wt, to) = folders(tmp.path());
    let secret = tmp.path().join("secret/.env");
    write(&secret, "SECRET=elsewhere\n");
    write(&main.join(".env"), "A=main\n");
    // the file is a link
    symlink(&secret, wt.join(".env")).unwrap();
    // a folder on the way is a link
    write(&tmp.path().join("secret/config/app.ini"), "x=elsewhere\n");
    write(&main.join("config/app.ini"), "x=main\n");
    symlink(tmp.path().join("secret/config"), wt.join("config")).unwrap();
    // a link to a folder, listed as a file
    write(&main.join("linked-dir"), "x\n");
    symlink(tmp.path().join("secret"), wt.join("linked-dir")).unwrap();

    let saved = prepare::save_changed_copies(&main, &wt, &list(&[".env", "config/app.ini", "linked-dir"]), &to).unwrap();
    assert_eq!(saved, Vec::<String>::new());
    assert!(!to.exists());
    assert_eq!(std::fs::read_to_string(&secret).unwrap(), "SECRET=elsewhere\n");
}

#[cfg(unix)]
#[test]
fn a_link_at_the_save_place_is_replaced_not_written_through() {
    use std::os::unix::fs::symlink;
    let tmp = tempfile::tempdir().unwrap();
    let (main, wt, to) = folders(tmp.path());
    write(&main.join(".env"), "A=main\n");
    write(&wt.join(".env"), "A=changed\n");
    let target = tmp.path().join("victim.txt");
    write(&target, "untouched\n");
    std::fs::create_dir_all(&to).unwrap();
    symlink(&target, to.join(".env")).unwrap();
    assert_eq!(prepare::save_changed_copies(&main, &wt, &list(&[".env"]), &to).unwrap(), [".env"]);
    assert!(!std::fs::symlink_metadata(to.join(".env")).unwrap().file_type().is_symlink());
    assert_eq!(std::fs::read_to_string(to.join(".env")).unwrap(), "A=changed\n");
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "untouched\n");
}

/// The copy into a new worktree still copies files and folders, with their modes and links: GNU cp with --reflink=auto on
/// Linux, the APFS clone (and cp -a after it) on macOS. Not on Windows: this test's worktree uses git and a shell's links.
#[cfg(unix)]
#[test]
fn the_copy_into_a_new_worktree_still_copies_files_folders_modes_and_links() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    use std::process::Command;
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("repo");
    std::fs::create_dir(&repo).unwrap();
    let git = |args: &[&str]| assert!(Command::new("git").args(args).current_dir(&repo).status().unwrap().success(), "git {args:?}");
    git(&["init", "-q", "-b", "main"]);
    write(&repo.join(".gitignore"), ".env\nnode_modules/\nbin-tool\nlink-env\n");
    git(&["add", ".gitignore"]);
    git(&["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "-m", "init"]);
    write(&repo.join(".env"), "APP_KEY=secret\n");
    write(&repo.join("node_modules/pkg/index.js"), "module.exports = 1\n");
    write(&repo.join("bin-tool"), "#!/bin/sh\n");
    std::fs::set_permissions(repo.join("bin-tool"), std::fs::Permissions::from_mode(0o755)).unwrap();
    symlink(".env", repo.join("link-env")).unwrap();
    let wt = gizai_agents::worktree::ensure(&repo, &tmp.path().join("wt"), "KADE-1", "Export invoices", "main").unwrap().path;

    let plan = Prepare { copy: list(&[".env", "node_modules/", "bin-tool", "link-env"]), install: false, setup: None };
    let did = prepare::prepare(&repo, &wt, &plan, None, None).unwrap();
    assert_eq!(did.copied, [".env", "node_modules/", "bin-tool", "link-env"], "{did:?}");
    assert!(did.failed.is_empty(), "{:?}", did.failed);
    assert_eq!(std::fs::read_to_string(wt.join(".env")).unwrap(), "APP_KEY=secret\n");
    assert_eq!(std::fs::read_to_string(wt.join("node_modules/pkg/index.js")).unwrap(), "module.exports = 1\n");
    assert_eq!(std::fs::metadata(wt.join("bin-tool")).unwrap().permissions().mode() & 0o777, 0o755, "the mode is kept");
    assert_eq!(std::fs::read_link(wt.join("link-env")).unwrap(), Path::new(".env"), "a link is copied as a link");

    // and what the copy put there unchanged saves nothing before the worktree goes
    assert_eq!(prepare::save_changed_copies(&repo, &wt, &plan.copy, &tmp.path().join("saved")).unwrap(), Vec::<String>::new());
}
