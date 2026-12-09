//! GA-434 QA: an agent's result line is `HERSIR_RESULT: {…}`, and a `GIZAI_RESULT: {…}` line still gives its outcome;
//! new runs' temp folders go in `/var/tmp/hersir-<uid>` (`hersir` in TEMP on Windows), and what a card's runs left in the
//! older `gizai` place is emptied when its next run ends and removed with its worktree, the same way and with the same
//! checks, while new runs never use it.
use gizai_agents::{outcome, worktree};
use std::path::{Path, PathBuf};
use std::process::Command;

const READY: &str = r#"{"outcome":"ready_for_testing","summary":"Refunds work.","issues":[]}"#;
const PASS: &str = r#"{"outcome":"qa_pass","summary":"Tested.","issues":[]}"#;

#[test]
fn a_run_that_ends_with_hersir_result_gets_its_outcome() {
    let o = outcome::parse(&format!("I fixed it.\n\nHERSIR_RESULT: {READY}\n")).unwrap();
    assert_eq!((o.outcome.as_str(), o.summary.as_str()), ("ready_for_testing", "Refunds work."));
    // with spaces before it, as a CLI may indent it
    assert_eq!(outcome::parse(&format!("Done.\n   HERSIR_RESULT: {PASS}")).unwrap().outcome, "qa_pass");
}

#[test]
fn a_run_that_ends_with_gizai_result_still_gets_its_outcome() {
    let o = outcome::parse(&format!("I fixed it.\nGIZAI_RESULT: {READY}")).unwrap();
    assert_eq!(o.outcome, "ready_for_testing");
}

#[test]
fn the_last_result_line_counts_whichever_name_it_has() {
    assert_eq!(outcome::parse(&format!("HERSIR_RESULT: {READY}\nthen more\nGIZAI_RESULT: {PASS}")).unwrap().outcome, "qa_pass");
    assert_eq!(outcome::parse(&format!("GIZAI_RESULT: {PASS}\nHERSIR_RESULT: {READY}")).unwrap().outcome, "ready_for_testing");
    // the last one is broken: no outcome, as before GA-434
    assert_eq!(outcome::parse(&format!("HERSIR_RESULT: {READY}\nGIZAI_RESULT: {{nope")), None);
}

#[test]
fn other_lines_are_no_result_line() {
    for text in [format!("RESULT: {PASS}"), format!("My HERSIR_RESULT: {PASS}"), format!("hersir_result: {PASS}"),
                 format!("HERSIR_RESULTS: {PASS}"), format!("HERSIR_RESULT {PASS}"), "HERSIR_RESULT: {\"outcome\":\"shipped\"}".to_string()] {
        assert_eq!(outcome::parse(&text), None, "{text}");
    }
    assert!(outcome::is_result_line("  HERSIR_RESULT: {}") && outcome::is_result_line("GIZAI_RESULT: {}"));
    assert!(!outcome::is_result_line("say HERSIR_RESULT: {}") && !outcome::is_result_line("HERSIR_RESULT {}"));
    assert!(outcome::has_result_line("a\nb HERSIR_RESULT: x") && outcome::has_result_line("GIZAI_RESULT:"));
    assert!(!outcome::has_result_line("no result here, HERSIR_RESULT without a colon"));
    assert_eq!(outcome::RESULT_PREFIXES, ["HERSIR_RESULT:", "GIZAI_RESULT:"]);
}

#[test]
fn the_changelog_and_learned_lines_come_from_either_name() {
    let line = r#"{"outcome":"ready_for_testing","summary":"s","issues":[],"changelog":{"type":"fixed","text":"Refunds work."},"learned":["The fake CLI ignores --effort"]}"#;
    for name in ["HERSIR_RESULT", "GIZAI_RESULT"] {
        let text = format!("Done.\n{name}: {line}");
        assert_eq!(outcome::changelog(&text), Some(("fixed".to_string(), "Refunds work.".to_string())), "{name}");
        assert_eq!(outcome::learned(&text), ["The fake CLI ignores --effort"], "{name}");
    }
}

#[test]
fn the_older_temp_base_is_gizai_in_the_hersir_ones_place() {
    let older = |p: &str| worktree::older_temp_base(Path::new(p));
    assert_eq!(older("/var/tmp/hersir-1000"), Some(PathBuf::from("/var/tmp/gizai-1000")));
    assert_eq!(older("/var/tmp/hersir-4294967295"), Some(PathBuf::from("/var/tmp/gizai-4294967295")));
    assert_eq!(older("/home/u/AppData/Local/Temp/hersir"), Some(PathBuf::from("/home/u/AppData/Local/Temp/gizai")));
    // a folder of another name (a test's own, the older one itself) has none
    for none in ["/tmp/run-temp", "/var/tmp/hersirx-1000", "/var/tmp/gizai-1000", "/var/tmp/my-hersir-1000", "/"] {
        assert_eq!(older(none), None, "{none}");
    }
    // this computer's: the new place is hersir, and the older one gizai
    let base = worktree::temp_base();
    #[cfg(unix)]
    {
        // SAFETY: getuid has no preconditions.
        let uid = unsafe { libc::getuid() };
        assert_eq!(base, PathBuf::from(format!("/var/tmp/hersir-{uid}")));
        assert_eq!(worktree::older_temp_base(&base), Some(PathBuf::from(format!("/var/tmp/gizai-{uid}"))));
    }
    #[cfg(windows)]
    {
        assert_eq!(base, std::env::temp_dir().join("hersir"));
        assert_eq!(worktree::older_temp_base(&base), Some(std::env::temp_dir().join("gizai")));
    }
}

/// A temp folder by its real path, the way git and Hersir report it (as run_temp_test.rs makes it).
fn real_tempdir() -> tempfile::TempDir {
    let base = std::env::temp_dir().canonicalize().unwrap();
    let base = PathBuf::from(base.to_string_lossy().trim_start_matches(r"\\?\").to_string());
    tempfile::tempdir_in(base).unwrap()
}

#[cfg(unix)]
fn card_folder(data: &Path, card: &str) -> PathBuf {
    let wt = data.join("worktrees").join(card.split('-').next().unwrap()).join(card);
    std::fs::create_dir_all(&wt).unwrap();
    wt
}

fn entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

fn fill(dir: &Path) {
    std::fs::write(dir.join("a.txt"), "a").unwrap();
    std::fs::create_dir_all(dir.join("b/c")).unwrap();
    std::fs::write(dir.join("b/c/d.sqlite"), "d").unwrap();
}

// Linux and macOS only: Unix modes and symlinks.
#[cfg(unix)]
#[test]
fn what_a_card_left_in_the_older_folder_is_emptied_when_its_run_ends_and_removed_with_it_and_new_runs_never_use_it() {
    use std::os::unix::fs::symlink;
    let tmp = real_tempdir();
    let base = tmp.path().join("hersir-1000");
    let older = tmp.path().join("gizai-1000");
    assert_eq!(worktree::older_temp_base(&base).as_deref(), Some(older.as_path()));
    let wt = card_folder(&tmp.path().join("data"), "KADE-9");
    let outside = tmp.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("keep.txt"), "mine").unwrap();
    let kept = || std::fs::read_to_string(outside.join("keep.txt")).unwrap() == "mine";

    // what a run of an older Hersir left: the card's folder in gizai-1000, with files and a link out of it
    let old = worktree::prepare_run_temp(&older, &wt).unwrap();
    fill(&old);
    symlink(&outside, old.join("link")).unwrap();
    // nothing in the new place yet: the run's end empties the older folder, which stays
    worktree::empty_run_temp(&base, &wt).unwrap();
    assert!(old.is_dir() && entries(&old).is_empty(), "{:?}", entries(&old));
    assert!(kept(), "links aren't followed");

    // a new run: its folder is in hersir-1000; the older one is left as it is
    fill(&old);
    let dir = worktree::prepare_run_temp(&base, &wt).unwrap();
    assert_eq!(dir.parent(), Some(base.as_path()));
    assert_eq!(dir.file_name(), old.file_name(), "the same name, in the new place");
    assert_eq!(entries(&old), ["a.txt", "b"], "a new run doesn't touch the older folder");

    // its end: both emptied, both stay
    fill(&dir);
    worktree::empty_run_temp(&base, &wt).unwrap();
    assert!(dir.is_dir() && entries(&dir).is_empty() && old.is_dir() && entries(&old).is_empty());

    // the worktree goes (or moves to another card): both removed, the older base itself stays, another card's stays
    let other = card_folder(&tmp.path().join("data"), "KADE-10");
    let other_old = worktree::prepare_run_temp(&older, &other).unwrap();
    std::fs::write(other_old.join("x.txt"), "x").unwrap();
    fill(&dir);
    fill(&old);
    symlink(&outside, old.join("link")).unwrap();
    worktree::remove_run_temp(&base, &wt).unwrap();
    assert!(std::fs::symlink_metadata(&dir).is_err() && std::fs::symlink_metadata(&old).is_err(), "both gone");
    assert!(older.is_dir() && other_old.join("x.txt").is_file(), "{:?}", entries(&older));
    assert!(kept(), "links aren't followed");
}

#[cfg(unix)]
#[test]
fn an_older_folder_open_to_others_or_a_link_is_left_alone_and_the_run_still_ends_well() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let tmp = real_tempdir();
    let base = tmp.path().join("hersir-1000");
    let older = tmp.path().join("gizai-1000");
    let wt = card_folder(&tmp.path().join("data"), "KADE-11");
    let dir = worktree::prepare_run_temp(&base, &wt).unwrap();

    // open to others: nothing in it is touched, and the run's own folder is emptied as usual
    let old = worktree::run_temp_in(&older, &wt);
    std::fs::create_dir_all(&old).unwrap();
    std::fs::set_permissions(&older, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(old.join("theirs.txt"), "t").unwrap();
    fill(&dir);
    worktree::empty_run_temp(&base, &wt).unwrap();
    assert!(entries(&dir).is_empty());
    assert_eq!(entries(&old), ["theirs.txt"]);
    worktree::remove_run_temp(&base, &wt).unwrap();
    assert!(!dir.exists() && old.join("theirs.txt").is_file());

    // a link in its place, to a private folder of yours: never followed
    std::fs::remove_dir_all(&older).unwrap();
    let mine = tmp.path().join("mine");
    std::fs::create_dir(&mine).unwrap();
    std::fs::set_permissions(&mine, std::fs::Permissions::from_mode(0o700)).unwrap();
    let there = worktree::run_temp_in(&mine, &wt);
    std::fs::create_dir(&there).unwrap();
    std::fs::write(there.join("keep.txt"), "mine").unwrap();
    symlink(&mine, &older).unwrap();
    let dir = worktree::prepare_run_temp(&base, &wt).unwrap();
    worktree::empty_run_temp(&base, &wt).unwrap();
    worktree::remove_run_temp(&base, &wt).unwrap();
    assert!(!dir.exists());
    assert_eq!(std::fs::read_to_string(there.join("keep.txt")).unwrap(), "mine", "the link's target is left alone");
}

fn git(dir: &Path, args: &[&str]) { assert!(Command::new("git").args(args).current_dir(dir).status().unwrap().success(), "git {args:?}"); }

#[test]
fn the_older_folder_goes_with_the_cards_worktree() {
    let tmp = real_tempdir();
    let repo = tmp.path().join("repo");
    std::fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "--allow-empty", "-m", "init"]);
    let wts = tmp.path().join("wt");
    let base = tmp.path().join("hersir");
    let older = tmp.path().join("gizai");
    let a = worktree::ensure(&repo, &wts, "KADE-4", "Four", "main").unwrap();
    let b = worktree::ensure(&repo, &wts, "KADE-5", "Five", "main").unwrap();
    let (old_a, old_b) = (worktree::prepare_run_temp(&older, &a.path).unwrap(), worktree::prepare_run_temp(&older, &b.path).unwrap());
    fill(&old_a);
    std::fs::write(old_b.join("x.txt"), "x").unwrap();

    let out = worktree::remove_card_worktree_with(&repo, &wts, &base, &a.branch, false);
    assert_eq!(out.removed.as_deref(), Some(a.path.as_path()), "{:?}", out.kept);
    assert!(!a.path.exists() && !old_a.exists(), "the worktree and what its runs left in the older folder are gone");
    assert_eq!(entries(&old_b), ["x.txt"], "another card's stays");
}
