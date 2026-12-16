//! HT-106 QA: Settings → Coding CLIs' Check again (src/components/CliSettings.tsx `checkAgain`) asks the CLIs again with
//! list_clis (`clis::list`), and the card's criterion is that it asks the CLI again. A fake OpenCode (a shell script) answers
//! `opencode auth list --format json --standalone` from a file: `[]` (not signed in) when the page opens, then, after you sign in
//! in a terminal, a list with a provider in it. Check again right after must say signed in, with the CLI asked a second time.
#![cfg(unix)]
use std::path::Path;

use gizai_core::clis::Cli;

/// A fake `opencode` whose `auth list` prints the file `auth` and notes each call in `calls`.
fn fake_opencode(dir: &Path) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let p = dir.join("opencode");
    let auth = dir.join("auth");
    let calls = dir.join("calls");
    std::fs::write(&auth, "[]\n").unwrap();
    std::fs::write(&p, format!(
        "#!/bin/sh\nif [ \"$1\" = auth ]; then echo \"$*\" >> '{}'; cat '{}'; exit 0; fi\nexit 0\n", calls.display(), auth.display())).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p
}

fn row(st: &gizai_lib::AppState) -> gizai_lib::clis::CliStatus {
    gizai_lib::clis::list(st).unwrap().into_iter().find(|c| c.cli.kind == "opencode").expect("the OpenCode row")
}

#[test]
fn check_again_right_after_you_sign_in_in_a_terminal_asks_opencode_again_and_says_signed_in() {
    let dir = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(dir.path());
    let bin = fake_opencode(dir.path());
    let mut list: Vec<Cli> = gizai_lib::clis::list(&st).unwrap().into_iter().map(|c| c.cli).collect();
    list.push(Cli { name: "OpenCode".into(), kind: "opencode".into(), command: bin.display().to_string(), ..Default::default() });
    gizai_lib::clis::save(&st, list).unwrap();
    // the page opens: not signed in, with what to type
    let first = row(&st);
    assert_eq!(first.problem, None, "the fake is found: {:?}", first.problem);
    assert_eq!((first.login, first.login_hint), ("no", Some("opencode auth login")));
    let asked = std::fs::read_to_string(dir.path().join("calls")).unwrap().lines().count();
    // you type `opencode auth login` in a terminal and sign in
    std::fs::write(dir.path().join("auth"), r#"[{"provider":"opencode","type":"api"}]"#).unwrap();
    // Check again (list_clis), a few seconds later
    let again = row(&st);
    let asked_again = std::fs::read_to_string(dir.path().join("calls")).unwrap().lines().count();
    assert!(asked_again > asked, "Check again asks OpenCode again: `auth list` ran {asked} times before and {asked_again} after");
    assert_eq!(again.login, "yes", "Check again right after you signed in says signed in");
}
