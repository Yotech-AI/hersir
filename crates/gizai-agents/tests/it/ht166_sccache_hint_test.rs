//! HT-166 QA: `prepare::sccache_hint(folders, path)`, what Settings → Data's "Install sccache to share Rust builds between
//! cards." goes by: true when one of the folders has a Cargo.toml file at its top and sccache isn't on `path` (looked up as
//! `shared_rust_cache` does, `os::find_in`). Scratch folders and a PATH of the test's own only.
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use gizai_agents::prepare::sccache_hint;

/// A folder with a program named sccache in it (never run): an executable file on Unix, sccache.exe on Windows.
fn with_sccache(dir: &Path) -> OsString {
    let bin = dir.join("with-sccache");
    std::fs::create_dir_all(&bin).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let f = bin.join("sccache");
        std::fs::write(&f, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    #[cfg(windows)]
    std::fs::write(bin.join("sccache.exe"), "").unwrap();
    bin.into_os_string()
}

/// An empty folder: a PATH without sccache.
fn without_sccache(dir: &Path) -> OsString {
    let bin = dir.join("empty-bin");
    std::fs::create_dir_all(&bin).unwrap();
    bin.into_os_string()
}

fn folder(dir: &Path, name: &str) -> PathBuf {
    let f = dir.join(name);
    std::fs::create_dir_all(&f).unwrap();
    f
}

fn rust(dir: &Path, name: &str) -> PathBuf {
    let f = folder(dir, name);
    std::fs::write(f.join("Cargo.toml"), "[package]\nname = \"a\"\n").unwrap();
    f
}

#[test]
fn a_rust_folder_and_no_sccache_on_the_path_shows_the_hint() {
    let tmp = tempfile::tempdir().unwrap();
    let path = without_sccache(tmp.path());
    assert!(sccache_hint(&[rust(tmp.path(), "rust")], &path));
    // an empty PATH finds nothing either
    assert!(sccache_hint(&[tmp.path().join("rust")], &OsString::new()));
}

#[test]
fn sccache_on_the_path_hides_it() {
    let tmp = tempfile::tempdir().unwrap();
    let folders = [rust(tmp.path(), "rust")];
    assert!(!sccache_hint(&folders, &with_sccache(tmp.path())));
    // anywhere on the PATH, after a folder without it too
    let path = std::env::join_paths([without_sccache(tmp.path()), with_sccache(tmp.path())]).unwrap();
    assert!(!sccache_hint(&folders, &path));
}

#[cfg(unix)]
#[test]
fn an_sccache_file_that_isnt_executable_isnt_sccache() {
    let tmp = tempfile::tempdir().unwrap();
    let bin = folder(tmp.path(), "bin");
    std::fs::write(bin.join("sccache"), "not a program").unwrap();
    assert!(sccache_hint(&[rust(tmp.path(), "rust")], bin.as_os_str()));
}

#[test]
fn no_rust_project_no_hint() {
    let tmp = tempfile::tempdir().unwrap();
    let path = without_sccache(tmp.path());
    // a folder without Cargo.toml
    let plain = folder(tmp.path(), "plain");
    std::fs::write(plain.join("package.json"), "{}").unwrap();
    assert!(!sccache_hint(&[&plain], &path));
    // Cargo.toml only in a subfolder
    let nested = folder(tmp.path(), "nested");
    rust(&nested, "crate");
    assert!(!sccache_hint(&[&nested], &path));
    // a folder named Cargo.toml
    let odd = folder(tmp.path(), "odd");
    folder(&odd, "Cargo.toml");
    assert!(!sccache_hint(&[&odd], &path));
    // a folder that isn't there
    assert!(!sccache_hint(&[tmp.path().join("gone")], &path));
    // no folders at all
    assert!(!sccache_hint::<PathBuf>(&[], &path));
}

#[test]
fn one_rust_folder_among_others_is_enough() {
    let tmp = tempfile::tempdir().unwrap();
    let path = without_sccache(tmp.path());
    let folders = [folder(tmp.path(), "a"), tmp.path().join("gone"), rust(tmp.path(), "b"), folder(tmp.path(), "c")];
    assert!(sccache_hint(&folders, &path));
    assert!(!sccache_hint(&folders, &with_sccache(tmp.path())));
}
