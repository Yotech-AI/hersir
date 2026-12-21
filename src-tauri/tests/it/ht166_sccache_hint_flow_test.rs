//! HT-166 QA: the command behind Settings → Data's "Install sccache to share Rust builds between cards."
//! (`worktrees::sccache_hint`) looks only at the linked folders of projects that aren't archived, and at the PATH the runs
//! use (`runs::command_path`). Scratch project folders only. That PATH is this computer's (on Linux with the login shell's
//! added), so where sccache is installed the hint is false; the tests compare with what that PATH holds, and
//! `gizai-agents`'s ht166_sccache_hint_test covers both answers with a PATH of its own.
use std::path::{Path, PathBuf};

use gizai_core::model::ProjectInput;
use gizai_lib::worktrees::sccache_hint;

fn project(st: &gizai_lib::AppState, key: &str, status: &str, repo: Option<&Path>) {
    gizai_core::projects::create(&st.db, &st.you_id, ProjectInput { name: key.into(), key: key.into(), status: Some(status.into()),
        repo_path: repo.map(|r| r.to_string_lossy().to_string()), ..Default::default() }).unwrap();
}

fn rust_folder(dir: &Path, name: &str) -> PathBuf {
    let f = dir.join(name);
    std::fs::create_dir_all(&f).unwrap();
    std::fs::write(f.join("Cargo.toml"), "[package]\nname = \"a\"\n").unwrap();
    f
}

/// What the hint says when a Rust project counts: true unless sccache is on the PATH the runs use.
fn no_sccache() -> bool {
    gizai_agents::os::find_in("sccache", &gizai_lib::runs::command_path()).is_none()
}

#[test]
fn no_projects_no_hint() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    assert_eq!(sccache_hint(&st), Ok(false));
}

#[test]
fn an_archived_rust_project_or_one_without_a_folder_gives_no_hint() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    project(&st, "OLD", "archived", Some(&rust_folder(tmp.path(), "old")));
    project(&st, "NONE", "active", None);
    project(&st, "PLAIN", "active", Some(&tmp.path().join("plain")));
    std::fs::create_dir_all(tmp.path().join("plain")).unwrap();
    assert_eq!(sccache_hint(&st), Ok(false));
}

#[test]
fn a_project_with_an_empty_folder_path_gives_no_hint() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    project(&st, "BLANK", "active", Some(Path::new("")));
    assert_eq!(sccache_hint(&st), Ok(false));
}

#[test]
fn a_rust_project_that_isnt_archived_counts_in_every_other_status() {
    for status in ["planned", "active", "paused", "done"] {
        let tmp = tempfile::tempdir().unwrap();
        let st = gizai_lib::test_state(tmp.path());
        project(&st, "PLAIN", "active", Some(&tmp.path().join("plain")));
        project(&st, "OLD", "archived", None);
        project(&st, "RUST", status, Some(&rust_folder(tmp.path(), "rust")));
        assert_eq!(sccache_hint(&st), Ok(no_sccache()), "a Rust project in {status}");
    }
}

#[test]
fn archiving_the_rust_project_hides_it_again() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let folder = rust_folder(tmp.path(), "rust");
    project(&st, "RUST", "active", Some(&folder));
    assert_eq!(sccache_hint(&st), Ok(no_sccache()));
    let p = gizai_core::projects::list(&st.db).unwrap().into_iter().find(|p| p.key == "RUST").unwrap();
    gizai_core::projects::update(&st.db, &st.you_id, &p.id, ProjectInput { name: p.name.clone(), key: p.key.clone(),
        status: Some("archived".into()), repo_path: p.repo_path.clone(), ..Default::default() }).unwrap();
    assert_eq!(sccache_hint(&st), Ok(false));
}
