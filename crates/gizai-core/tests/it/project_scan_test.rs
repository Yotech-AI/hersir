// The first start's scan of a projects folder for git repositories. It reads files only, so the tests write a
// repository's .git by hand.
use std::fs;
use std::path::Path;

use gizai_core::project_scan::{guess, scan};

const LOG: &str = "0000 1111 Jef <j@example.com> 1700000000 +0100\tcommit (initial): first\n1111 2222 Jef <j@example.com> 1763900000 +0100\tcommit: second\n";

fn repo(dir: &Path, remote: Option<&str>, branch: &str, files: &[&str]) {
    fs::create_dir_all(dir.join(".git/logs")).unwrap();
    fs::write(dir.join(".git/HEAD"), format!("ref: refs/heads/{branch}\n")).unwrap();
    let mut config = "[core]\n\trepositoryformatversion = 0\n".to_string();
    if let Some(url) = remote {
        config.push_str(&format!("[remote \"upstream\"]\n\turl = https://example.com/other.git\n[remote \"origin\"]\n\turl = {url}\n\tfetch = +refs/heads/*:refs/remotes/origin/*\n"));
    }
    fs::write(dir.join(".git/config"), config).unwrap();
    fs::write(dir.join(".git/logs/HEAD"), LOG).unwrap();
    for f in files {
        if let Some(d) = f.strip_suffix('/') { fs::create_dir_all(dir.join(d)).unwrap() } else { fs::write(dir.join(f), "").unwrap() }
    }
}

#[test]
fn finds_repositories_with_their_link_branch_stack_and_last_activity() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    repo(&root.join("webshop"), Some("git@github.com:groene-fiets/webshop.git"), "main", &["composer.json", "artisan", "package.json"]);
    repo(&root.join("portal"), Some("https://github.com/kade-logistics/portal"), "develop", &["package.json", "next.config.mjs"]);
    repo(&root.join("sandbox"), None, "main", &["Cargo.toml"]);
    repo(&root.join("studio-noord/website"), Some("https://bitbucket.org/studio-noord/website.git"), "main", &["astro.config.mjs", "package.json"]);
    fs::create_dir_all(root.join("notes")).unwrap();
    repo(&root.join(".hidden"), None, "main", &[]);
    repo(&root.join("node_modules/pkg"), None, "main", &[]);
    repo(&root.join("studio-noord/vendor"), None, "main", &[]);
    repo(&root.join("studio-noord/website/packages/ui"), None, "main", &[]);

    let s = scan(root, &[]);
    assert!(s.problems.is_empty(), "{:?}", s.problems);
    let names: Vec<_> = s.repos.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["portal", "sandbox", "webshop", "website"]);

    let web = s.repos.iter().find(|r| r.name == "webshop").unwrap();
    assert_eq!(web.remote_url.as_deref(), Some("https://github.com/groene-fiets/webshop"));
    assert_eq!(web.branch.as_deref(), Some("main"));
    assert_eq!(web.stack, ["Laravel"]);
    assert_eq!(web.last_activity_at, Some(1_763_900_000_000));
    assert_eq!(web.project, None);

    let portal = s.repos.iter().find(|r| r.name == "portal").unwrap();
    assert_eq!(portal.branch.as_deref(), Some("develop"));
    assert_eq!(portal.stack, ["Next.js"]);
    assert_eq!(s.repos.iter().find(|r| r.name == "sandbox").unwrap().remote_url, None);
    assert_eq!(s.repos.iter().find(|r| r.name == "sandbox").unwrap().stack, ["Rust"]);
    let site = s.repos.iter().find(|r| r.name == "website").unwrap();
    assert_eq!(site.remote_url.as_deref(), Some("https://bitbucket.org/studio-noord/website"));
    assert_eq!(site.stack, ["Astro"]);
}

#[test]
fn names_the_project_that_has_a_folder_already() {
    let tmp = tempfile::tempdir().unwrap();
    repo(&tmp.path().join("api"), None, "main", &[]);
    repo(&tmp.path().join("web"), None, "main", &[]);
    let s = scan(tmp.path(), &[("Kade API".into(), tmp.path().join("api/")), ("Gone".into(), tmp.path().join("no-such-folder"))]);
    assert_eq!(s.repos[0].project.as_deref(), Some("Kade API"));
    assert_eq!(s.repos[1].project, None);
}

#[test]
fn the_folder_itself_can_be_the_repository() {
    let tmp = tempfile::tempdir().unwrap();
    repo(tmp.path(), None, "main", &["go.mod"]);
    let s = scan(tmp.path(), &[]);
    assert_eq!(s.repos.len(), 1);
    assert_eq!(s.repos[0].stack, ["Go"]);
}

#[test]
fn the_branch_is_the_repositorys_main_one_not_the_one_checked_out() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("x");
    let git = dir.join(".git");
    let branch = || scan(tmp.path(), &[]).repos[0].branch.clone();
    repo(&dir, None, "feature/new-login", &[]);
    assert_eq!(branch().as_deref(), Some("feature/new-login"), "nothing else to go by");

    fs::write(git.join("packed-refs"), "# pack-refs with: peeled fully-peeled sorted\n4b825dc642cb6eb9a060e54bf8d69288fbee4904 refs/heads/master\n").unwrap();
    assert_eq!(branch().as_deref(), Some("master"));
    fs::create_dir_all(git.join("refs/heads")).unwrap();
    fs::write(git.join("refs/heads/main"), "4b825dc642cb6eb9a060e54bf8d69288fbee4904\n").unwrap();
    assert_eq!(branch().as_deref(), Some("main"), "main before master");

    fs::create_dir_all(git.join("refs/remotes/origin")).unwrap();
    fs::write(git.join("refs/remotes/origin/HEAD"), "ref: refs/remotes/origin/develop\n").unwrap();
    assert_eq!(branch().as_deref(), Some("develop"), "origin's default first");
    fs::write(git.join("refs/remotes/origin/HEAD"), "ref: refs/remotes/origin/--upload-pack=evil\n").unwrap();
    assert_eq!(branch().as_deref(), Some("main"), "not one git could read as an option");
}

#[test]
fn lists_500_repositories_at_most_and_says_so() {
    let tmp = tempfile::tempdir().unwrap();
    for i in 0..502 {
        fs::create_dir_all(tmp.path().join(format!("repo-{i:03}/.git"))).unwrap();
    }
    let s = scan(tmp.path(), &[]);
    assert_eq!(s.repos.len(), 500);
    assert_eq!(s.problems, ["Only the first 500 repositories are listed."]);
}

#[test]
fn a_worktree_or_submodule_is_not_a_repository_of_its_own() {
    let tmp = tempfile::tempdir().unwrap();
    fs::create_dir_all(tmp.path().join("card")).unwrap();
    fs::write(tmp.path().join("card/.git"), "gitdir: /somewhere/.git/worktrees/card\n").unwrap();
    assert!(scan(tmp.path(), &[]).repos.is_empty());
}

#[test]
fn a_head_or_link_git_could_read_as_an_option_is_left_out() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("x");
    repo(&dir, Some("-oProxyCommand=evil"), "--upload-pack=evil", &[]);
    let s = scan(tmp.path(), &[]);
    assert_eq!(s.repos[0].branch, None);
    assert_eq!(s.repos[0].remote_url, None);

    fs::write(dir.join(".git/HEAD"), "4b825dc642cb6eb9a060e54bf8d69288fbee4904\n").unwrap();
    assert_eq!(scan(tmp.path(), &[]).repos[0].branch, None, "a detached HEAD");
    fs::write(dir.join(".git/HEAD"), "ref: refs/heads/feature/new login\n").unwrap();
    assert_eq!(scan(tmp.path(), &[]).repos[0].branch, None, "no branch has a space");
    fs::write(dir.join(".git/HEAD"), "ref: refs/heads/.invalid\n").unwrap();
    assert_eq!(scan(tmp.path(), &[]).repos[0].branch, None, "what a reftable repository has in HEAD");
    fs::write(dir.join(".git/HEAD"), "ref: refs/heads/feature/new-login\n").unwrap();
    assert_eq!(scan(tmp.path(), &[]).repos[0].branch.as_deref(), Some("feature/new-login"));
}

#[test]
fn a_quoted_link_and_a_section_written_another_way_are_read() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("x");
    repo(&dir, None, "main", &[]);
    fs::write(dir.join(".git/config"), "[REMOTE   \"origin\"]\n  URL=\"https://github.com/kade-logistics/portal.git\"\n").unwrap();
    assert_eq!(scan(tmp.path(), &[]).repos[0].remote_url.as_deref(), Some("https://github.com/kade-logistics/portal"));
}

#[test]
fn the_last_activity_survives_names_that_arent_utf8_and_a_cut_inside_a_letter() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("x");
    repo(&dir, None, "main", &[]);
    let log = dir.join(".git/logs/HEAD");

    // a name in Latin-1, as an old git client wrote it
    let mut bytes = b"0000 1111 Andr\xe9 <a@example.com> 1763900000 +0100\tcommit: caf\xe9\n".to_vec();
    fs::write(&log, &bytes).unwrap();
    assert_eq!(scan(tmp.path(), &[]).repos[0].last_activity_at, Some(1_763_900_000_000));

    // only the end is read: the cut lands inside a two-byte letter of an older line
    bytes = "é".repeat(3000).into_bytes();
    bytes.extend_from_slice(b"\n1111 2222 Jef <j@example.com> 1763900001 +0100\tcommit: second\n");
    assert_eq!((bytes.len() - 4096) % 2, 1, "the last 4096 bytes start inside a letter");
    fs::write(&log, &bytes).unwrap();
    assert_eq!(scan(tmp.path(), &[]).repos[0].last_activity_at, Some(1_763_900_001_000));

    for odd in ["", "no tab here\n", "1111 2222 Jef <j@example.com> soon +0100\tcommit: x\n", "1111 2222 Jef <j@example.com> 9223372036854775807 +0100\tcommit: x\n"] {
        fs::write(&log, odd).unwrap();
        assert_eq!(scan(tmp.path(), &[]).repos[0].last_activity_at, None, "{odd:?}");
    }
    fs::remove_file(&log).unwrap();
    assert_eq!(scan(tmp.path(), &[]).repos[0].last_activity_at, None);
}

// A pipe where git's files should be would keep a read waiting for ever.
#[cfg(unix)]
#[test]
fn only_plain_files_are_read() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("x");
    repo(&dir, Some("https://github.com/kade-logistics/portal"), "main", &[]);
    for name in ["config", "HEAD", "logs/HEAD"] {
        let file = dir.join(".git").join(name);
        fs::remove_file(&file).unwrap();
        assert!(std::process::Command::new("mkfifo").arg(&file).status().unwrap().success());
    }
    let s = scan(tmp.path(), &[]);
    assert_eq!((s.repos[0].remote_url.as_deref(), s.repos[0].branch.as_deref(), s.repos[0].last_activity_at), (None, None, None));
}

#[cfg(unix)]
#[test]
fn a_link_to_a_folder_is_not_followed() {
    let tmp = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    repo(&elsewhere.path().join("secret"), None, "main", &[]);
    repo(&tmp.path().join("mine"), None, "main", &[]);
    std::os::unix::fs::symlink(elsewhere.path(), tmp.path().join("link")).unwrap();
    std::os::unix::fs::symlink(elsewhere.path().join("secret"), tmp.path().join("secret")).unwrap();
    let names: Vec<_> = scan(tmp.path(), &[]).repos.into_iter().map(|r| r.name).collect();
    assert_eq!(names, ["mine"]);
}

#[test]
fn a_folder_that_isnt_there_or_isnt_a_full_path_is_a_problem_not_an_error() {
    let tmp = tempfile::tempdir().unwrap();
    let gone = tmp.path().join("gone");
    let s = scan(&gone, &[]);
    assert!(s.repos.is_empty());
    assert_eq!(s.problems, [format!("There is no folder at {}.", gone.display())]);

    fs::write(tmp.path().join("file"), "").unwrap();
    assert_eq!(scan(&tmp.path().join("file"), &[]).problems.len(), 1);

    let s = scan(Path::new("projects"), &[]);
    assert!(s.repos.is_empty());
    assert_eq!(s.problems, [format!("Give the folder's full path, like ~{}projects.", std::path::MAIN_SEPARATOR)]);
}

#[test]
fn guesses_the_first_usual_projects_folder_that_holds_a_repository() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    fs::create_dir_all(home.join("projects")).unwrap();
    assert_eq!(guess(home), None, "an empty one doesn't count");
    repo(&home.join("Code/app"), None, "main", &[]);
    let found = guess(home).unwrap();
    assert_eq!(Some(&found), gizai_core::folders::on_disk(&home.join("Code")).as_ref());
    assert_eq!(found.file_name().unwrap(), "Code", "as it is written on disk, also where code finds Code");
}
