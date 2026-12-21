//! HT-168 QA: one rule decides which uncommitted files keep a card's worktree (`worktree::work_files`). A change of a file's
//! mode alone, untracked files named like Hersir's scratch (`worktree::SCRATCH`) and ignored files don't count; every
//! other change does. `worktree::tidy` deletes the scratch and puts the modes back only when nothing else is there, and the
//! removal after a merge (`remove_card_worktree_within`) then finds the worktree clean. Scratch repositories only.
use gizai_agents::worktree;
use std::path::{Path, PathBuf};
use std::process::Command;

fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git").args(args).current_dir(dir).output().unwrap();
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8(o.stdout).unwrap()
}

/// A repository with a script and a readme on main, and `.env` and `target/` ignored.
fn repo(tmp: &Path) -> PathBuf {
    let repo = tmp.join("repo");
    std::fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    std::fs::write(repo.join(".gitignore"), ".env\ntarget/\n").unwrap();
    std::fs::create_dir(repo.join("scripts")).unwrap();
    std::fs::write(repo.join("scripts/test.sh"), "#!/bin/sh\necho ok\n").unwrap();
    std::fs::write(repo.join("readme.md"), "Kade\n").unwrap();
    git(&repo, &["add", "."]);
    // executable in the index on every system
    git(&repo, &["update-index", "--chmod=+x", "scripts/test.sh"]);
    git(&repo, &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "-m", "init"]);
    repo
}

fn paths(dir: &Path) -> Vec<String> { worktree::work_files(dir).unwrap().into_iter().map(|f| f.path).collect() }

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// The scratch names the agents left in the 16 worktrees of 21 Dec, at the top and deeper down.
fn leave_scratch(wt: &Path) {
    for f in [".qa-fix10.json", ".qa-half1.json", ".qa-full-suite-1.txt", ".gizai-tmp-run1.txt", ".gizai-tmp-pest-run1.txt",
              ".gizai-tmp-suite.txt", "tsconfig.tsbuildinfo", ".qa-shots/board.png", "qa-screenshots-APPI-8/one.png",
              "qa-screenshots-APPI-8/deeper/two.png", ".playwright-mcp/page-1.png", "src/app/tsconfig.app.tsbuildinfo",
              "docs/.qa-notes.txt", "drafts/.qa-run.json", "drafts/.gizai-tmp-x.txt"] {
        write(&wt.join(f), "scratch\n");
    }
}

#[test]
fn the_scratch_list_matches_a_name_at_any_depth_and_a_folder_pattern_only_a_folder() {
    for p in [".qa-fix10.json", ".qa-shots/", ".gizai-tmp-run1.txt", ".gizai-tmp/", "qa-screenshots-APPI-8/", "tsconfig.tsbuildinfo",
              ".playwright-mcp/", "docs/.qa-x.txt", "a/b/tsconfig.tsbuildinfo", ".qa-shots/a.png", "qa-screenshots-X/deep/b.png",
              "src/.playwright-mcp/"] {
        assert!(worktree::is_scratch(p), "{p} is scratch");
    }
    for p in ["notes.md", "qa-fix.json", "src/qa.rs", "qa-screenshots-APPI-8", "x.qa-1", "tsbuildinfo", "a.tsbuildinfo.bak",
              ".playwright-mcp", "gizai-tmp.txt", "docs/research/ttfb-1.txt", "memory-sizes.sql", ".qa"] {
        assert!(!worktree::is_scratch(p), "{p} isn't scratch");
    }
    assert_eq!(worktree::SCRATCH, [".qa-*", ".gizai-tmp*", "qa-screenshots-*/", ".qa-shots/", "*.tsbuildinfo", ".playwright-mcp/"]);
}

#[test]
fn scratch_only_keeps_nothing_and_tidy_deletes_it() {
    let tmp = real_tempdir();
    let repo = repo(tmp.path());
    let w = worktree::ensure(&repo, &tmp.path().join("wt"), "KADE-1", "One", "main").unwrap();
    leave_scratch(&w.path);
    write(&w.path.join(".env"), "APP_KEY=x\n");
    write(&w.path.join("target/debug/a.rlib"), "x");
    assert!(worktree::uncommitted(&w.path).unwrap() > 0, "git status sees the scratch");
    assert_eq!(paths(&w.path), Vec::<String>::new(), "but none of it keeps the worktree");

    assert!(worktree::tidy(&w.path).unwrap());
    assert_eq!(worktree::uncommitted(&w.path).unwrap(), 0, "git finds it clean: {}", git(&w.path, &["status", "--porcelain"]));
    for gone in [".qa-fix10.json", ".qa-shots", "qa-screenshots-APPI-8", ".playwright-mcp", "tsconfig.tsbuildinfo", "drafts", "docs"] {
        assert!(!w.path.join(gone).exists(), "{gone} is deleted");
    }
    assert!(!w.path.join("src").exists(), "a folder emptied by it goes too");
    assert!(w.path.join(".env").is_file() && w.path.join("target/debug/a.rlib").is_file(), "ignored files are left to the removal");
    assert!(w.path.join("readme.md").is_file() && w.path.join("scripts/test.sh").is_file(), "tracked files stay");
}

#[test]
fn scratch_beside_one_real_change_keeps_the_worktree_and_only_the_real_file_is_listed() {
    let tmp = real_tempdir();
    let repo = repo(tmp.path());
    let w = worktree::ensure(&repo, &tmp.path().join("wt"), "KADE-2", "Two", "main").unwrap();
    leave_scratch(&w.path);
    write(&w.path.join("readme.md"), "Kade, half done\n");
    let files = worktree::work_files(&w.path).unwrap();
    assert_eq!(files.len(), 1, "{files:?}");
    assert_eq!((files[0].path.as_str(), files[0].change), ("readme.md", worktree::FileChangeKind::Changed));

    // tidy leaves a worktree with work as it is: its scratch too
    assert!(!worktree::tidy(&w.path).unwrap());
    assert!(w.path.join(".qa-fix10.json").is_file() && w.path.join("qa-screenshots-APPI-8/one.png").is_file());
    assert_eq!(std::fs::read_to_string(w.path.join("readme.md")).unwrap(), "Kade, half done\n");

    // clear_scratch (Remove anyway's first step) deletes the scratch beside the work, and leaves the work
    assert!(worktree::clear_scratch(&w.path).unwrap() > 0);
    assert!(!w.path.join(".qa-fix10.json").exists() && !w.path.join("drafts").exists());
    assert_eq!(git(&w.path, &["status", "--porcelain"]).trim(), "M readme.md");
}

#[test]
fn every_change_that_isnt_scratch_keeps_the_worktree() {
    let tmp = real_tempdir();
    let repo = repo(tmp.path());
    let base = tmp.path().join("wt");
    let one = |id: &str| worktree::ensure(&repo, &base, id, id, "main").unwrap().path;
    use worktree::FileChangeKind::*;
    let kinds = |dir: &Path| worktree::work_files(dir).unwrap().into_iter().map(|f| (f.path, f.change)).collect::<Vec<_>>();

    // an untracked file outside the list, beside scratch
    let a = one("KADE-3");
    leave_scratch(&a);
    write(&a.join("memory-sizes.sql"), "select 1;\n");
    assert_eq!(kinds(&a), [("memory-sizes.sql".to_string(), New)]);
    // a deleted tracked file
    let b = one("KADE-4");
    std::fs::remove_file(b.join("readme.md")).unwrap();
    assert_eq!(kinds(&b), [("readme.md".to_string(), Deleted)]);
    // a staged new file, and a staged scratch file: staged is work
    let c = one("KADE-5");
    write(&c.join(".qa-report.json"), "{}\n");
    git(&c, &["add", "-f", ".qa-report.json"]);
    assert_eq!(paths(&c), [".qa-report.json"]);
    // an untracked folder with scratch and one other file: the folder keeps it, as git lists it
    let d = one("KADE-6");
    write(&d.join("reports/.qa-1.json"), "{}\n");
    write(&d.join("reports/summary.md"), "real\n");
    assert_eq!(paths(&d), ["reports/"]);
    // an untracked folder whose files are all scratch doesn't
    let e = one("KADE-7");
    write(&e.join("reports/.qa-1.json"), "{}\n");
    write(&e.join("reports/deep/tsconfig.tsbuildinfo"), "{}\n");
    assert_eq!(paths(&e), Vec::<String>::new());
    assert!(worktree::tidy(&e).unwrap() && !e.join("reports").exists());
    // a file named like a folder pattern is no folder: it keeps the worktree
    let f = one("KADE-8");
    write(&f.join("qa-screenshots-APPI-8"), "a file\n");
    assert_eq!(paths(&f), ["qa-screenshots-APPI-8"]);
    // the research notes of 21 Dec aren't on the list either
    let g = one("KADE-9");
    write(&g.join("docs/research/ttfb-1.txt"), "120 ms\n");
    assert_eq!(paths(&g), ["docs/"]);
}

#[cfg(unix)]
#[test]
fn a_change_of_mode_alone_keeps_nothing_and_tidy_puts_the_mode_back() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = real_tempdir();
    let repo = repo(tmp.path());
    let w = worktree::ensure(&repo, &tmp.path().join("wt"), "KADE-10", "Ten", "main").unwrap();
    let script = w.path.join("scripts/test.sh");
    assert_eq!(std::fs::metadata(&script).unwrap().permissions().mode() & 0o111, 0o111, "checked out executable");
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(git(&w.path, &["status", "--porcelain"]).trim(), "M scripts/test.sh", "git sees 100755 → 100644");
    assert_eq!(git(&w.path, &["-c", "core.fileMode=false", "status", "--porcelain"]), "", "and nothing else");
    assert_eq!(paths(&w.path), Vec::<String>::new(), "a mode change alone isn't work");
    leave_scratch(&w.path);
    assert_eq!(paths(&w.path), Vec::<String>::new(), "nor with scratch beside it");

    assert!(worktree::tidy(&w.path).unwrap());
    assert_eq!(std::fs::metadata(&script).unwrap().permissions().mode() & 0o111, 0o111, "the mode is back");
    assert_eq!(std::fs::read_to_string(&script).unwrap(), "#!/bin/sh\necho ok\n", "the content as it was");
    assert_eq!(git(&w.path, &["status", "--porcelain"]), "", "clean for git");

    // a mode change with a content change is work, and tidy leaves it alone
    std::fs::write(&script, "#!/bin/sh\necho changed\n").unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(paths(&w.path), ["scripts/test.sh"]);
    assert!(!worktree::tidy(&w.path).unwrap());
    assert_eq!(std::fs::metadata(&script).unwrap().permissions().mode() & 0o111, 0, "left as it is");
    // a staged mode change is work too
    git(&w.path, &["checkout", "--", "scripts/test.sh"]);
    git(&w.path, &["update-index", "--chmod=-x", "scripts/test.sh"]);
    assert_eq!(paths(&w.path), ["scripts/test.sh"]);
}

#[cfg(unix)]
#[test]
fn tidy_deletes_a_scratch_link_and_never_what_it_points_to() {
    let tmp = real_tempdir();
    let repo = repo(tmp.path());
    let w = worktree::ensure(&repo, &tmp.path().join("wt"), "KADE-11", "Eleven", "main").unwrap();
    let outside = tmp.path().join("outside");
    write(&outside.join("precious.txt"), "keep me\n");
    std::os::unix::fs::symlink(&outside, w.path.join(".qa-shots")).unwrap();
    std::os::unix::fs::symlink(outside.join("precious.txt"), w.path.join(".qa-link.txt")).unwrap();
    assert_eq!(paths(&w.path), Vec::<String>::new());
    assert!(worktree::tidy(&w.path).unwrap());
    assert!(std::fs::symlink_metadata(w.path.join(".qa-shots")).is_err() && std::fs::symlink_metadata(w.path.join(".qa-link.txt")).is_err());
    assert_eq!(std::fs::read_to_string(outside.join("precious.txt")).unwrap(), "keep me\n", "the link's target stays");
}

#[cfg(unix)]
#[test]
fn the_removal_after_a_merge_takes_a_worktree_with_only_scratch_and_mode_changes_and_keeps_one_with_work() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = real_tempdir();
    let repo = repo(tmp.path());
    let base = tmp.path().join("worktrees");
    let temp = tmp.path().join("run-temp");
    let a = worktree::ensure(&repo, &base.join("KADE"), "KADE-12", "Twelve", "main").unwrap();
    leave_scratch(&a.path);
    std::fs::set_permissions(a.path.join("scripts/test.sh"), std::fs::Permissions::from_mode(0o644)).unwrap();
    let r = worktree::remove_card_worktree_within(&repo, &base, &temp, &a.branch, true, Some(std::time::Duration::from_secs(60)));
    assert!(r.removed.is_some() && r.kept.is_none() && r.branch_deleted, "{r:?}");
    assert!(!a.path.exists());

    let b = worktree::ensure(&repo, &base.join("KADE"), "KADE-13", "Thirteen", "main").unwrap();
    leave_scratch(&b.path);
    write(&b.path.join("notes.md"), "real\n");
    let r = worktree::remove_card_worktree_within(&repo, &base, &temp, &b.branch, true, Some(std::time::Duration::from_secs(60)));
    assert!(r.removed.is_none() && r.kept.is_some(), "{r:?}");
    assert!(b.path.join("notes.md").is_file() && b.path.join(".qa-fix10.json").is_file(), "left as it was, scratch included");
}

/// A temp folder by its real path, the way git reports it (macOS's /var is /private/var; Windows' short names in full).
fn real_tempdir() -> tempfile::TempDir {
    let base = std::env::temp_dir().canonicalize().unwrap();
    let base = PathBuf::from(base.to_string_lossy().trim_start_matches(r"\\?\").to_string());
    tempfile::tempdir_in(base).unwrap()
}

#[test]
fn every_card_runs_prompt_on_every_cli_says_scratch_goes_in_the_temp_folder_never_in_the_worktree() {
    use gizai_agents::cli::Kind;
    use gizai_agents::prompt::{build, continue_prompt, rules_section, scratch_line, with_rules, RunRules, TaskContext};
    let line = "Temporary output, test logs, JSON reports and screenshots go in `/var/tmp/hersir-1000/KADE-1-ab12`, the run's temp \
folder ($TMPDIR), never in the worktree unless this prompt names a place there for them: a file left in the worktree keeps it from being \
cleaned up when the card is done.";
    assert_eq!(scratch_line(Some("/var/tmp/hersir-1000/KADE-1-ab12")), line);
    for kind in [Kind::ClaudeCode, Kind::Codex, Kind::Other, Kind::OpenCode, Kind::Acp, Kind::Grok, Kind::Antigravity, Kind::Muse] {
        for mode in ["", "acceptEdits", "bypassPermissions", "default"] {
            let r = RunRules { kind, mode: mode.into(), folders: vec![], temp_dir: Some("/var/tmp/hersir-1000/KADE-1-ab12".into()), agents_md: None };
            let s = rules_section(&r);
            assert_eq!(s.lines().filter(|l| *l == format!("- {line}")).count(), 1, "{kind:?} {mode:?}: {s}");
        }
    }
    // a new card's prompt and a continued one carry it
    let ctx = TaskContext { identifier: "KADE-1".into(), title: "t".into(), description_md: String::new(), acceptance_md: String::new(),
                            recent_comments: vec![], role: "qa".into(), qa_issues: vec![], limits: None, base: None,
                            project_goal_md: String::new(), builds_on: vec![] };
    let r = RunRules { kind: Kind::ClaudeCode, mode: String::new(), folders: vec![], temp_dir: Some("/var/tmp/hersir-1000/KADE-1-ab12".into()), agents_md: None };
    for p in [build(&ctx, "You are the QA Agent."), continue_prompt("stopped at the limit", None)] {
        assert!(with_rules(&p, &r).contains(line));
    }
    // without a temp folder: `.gizai-tmp`, which is on the scratch list, and never elsewhere in the worktree
    let none = scratch_line(None);
    assert!(none.contains("go in `.gizai-tmp` at the worktree's top, never elsewhere in the worktree")
            && none.contains("a file left in the worktree keeps it from being cleaned up"), "{none}");
    assert!(worktree::is_scratch(".gizai-tmp/") && worktree::is_scratch(".gizai-tmp-out.txt"));
    let r = RunRules { temp_dir: None, ..r };
    assert!(rules_section(&r).contains(&none));
    // Run this for me's output goes in a `.gizai-tmp-` file, which is scratch too
    assert!(gizai_agents::prompt::RUN_FOR_ME.contains("a file at your worktree's top whose name starts with `.gizai-tmp-`"));
}
