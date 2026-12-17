//! HT-116 QA: a Rust project's runs share their compiled crates through sccache (`prepare::shared_rust_cache`): a
//! worktree with a Cargo.toml at its top gets `RUSTC_WRAPPER` set to the sccache on the run's PATH; nothing without
//! one, without sccache, or when Hersir's own environment or the project's `.cargo/config.toml` names a wrapper already.
//! A program of its own: it changes `RUSTC_WRAPPER` in this process's environment (scripts/env.sh sets it when sccache
//! is installed).
// Linux and macOS only: the fake sccache is an executable file, which Windows finds by its extension instead.
#![cfg(unix)]
use std::ffi::OsString;
use std::path::Path;

use gizai_agents::prepare::shared_rust_cache;

/// A folder with an executable file named sccache in it (never run).
fn fake_sccache(dir: &Path) -> OsString {
    use std::os::unix::fs::PermissionsExt;
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let f = bin.join("sccache");
    std::fs::write(&f, "#!/bin/sh\nexit 0\n").unwrap();
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
    bin.into_os_string()
}

#[test]
fn a_rust_worktree_gets_sccache_as_its_wrapper_unless_one_is_set_already() {
    // SAFETY: this program's only test, so no other thread reads the environment meanwhile
    unsafe {
        std::env::remove_var("RUSTC_WRAPPER");
        std::env::remove_var("CARGO_BUILD_RUSTC_WRAPPER");
    }
    let tmp = tempfile::tempdir().unwrap();
    let path = fake_sccache(tmp.path());
    let sccache = tmp.path().join("bin/sccache").to_string_lossy().to_string();
    let wt = tmp.path().join("wt");
    std::fs::create_dir(&wt).unwrap();

    // no Cargo.toml at the top: not a Rust project
    assert!(shared_rust_cache(&wt, &path).is_empty());
    std::fs::write(wt.join("Cargo.toml"), "[package]\nname = \"a\"\n").unwrap();
    assert_eq!(shared_rust_cache(&wt, &path), [("RUSTC_WRAPPER".to_string(), sccache.clone())]);
    // no sccache on the PATH: nothing changes
    assert!(shared_rust_cache(&wt, &tmp.path().join("empty").into_os_string()).is_empty());
    // the project's own wrapper stays
    std::fs::create_dir(wt.join(".cargo")).unwrap();
    std::fs::write(wt.join(".cargo/config.toml"), "[build]\nrustc-wrapper = \"/opt/other\"\n").unwrap();
    assert!(shared_rust_cache(&wt, &path).is_empty());
    std::fs::remove_file(wt.join(".cargo/config.toml")).unwrap();
    assert_eq!(shared_rust_cache(&wt, &path).len(), 1);
    // Hersir's own environment names one: it stays
    unsafe { std::env::set_var("RUSTC_WRAPPER", "/opt/other") };
    assert!(shared_rust_cache(&wt, &path).is_empty());
    unsafe { std::env::set_var("RUSTC_WRAPPER", "") };
    assert_eq!(shared_rust_cache(&wt, &path).len(), 1, "an empty one names none");
    unsafe {
        std::env::remove_var("RUSTC_WRAPPER");
        std::env::set_var("CARGO_BUILD_RUSTC_WRAPPER", "/opt/other");
    }
    assert!(shared_rust_cache(&wt, &path).is_empty());
}
