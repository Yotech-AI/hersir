//! HT-4 QA: `hersir-mcp --help` (or `-h`) prints the shim's usage and exits with 0, on every system: its two ways to run
//! (plain, for a chat turn, and `--desktop`) and `--help`, and nothing of the Chief in a terminal (`--hook`,
//! `--status-line`). Those two flags are gone: the shim takes them as any other argument, so without Hersir's socket and
//! token it fails as it always does then, with nothing on stdout.
use std::process::{Command, Output, Stdio};

const SHIM: &str = env!("CARGO_BIN_EXE_hersir-mcp");

/// The shim with `args`, without the socket's and token's names (HERSIR_ and GIZAI_) and with stdin closed.
fn shim(args: &[&str]) -> Output {
    let mut c = Command::new(SHIM);
    for n in ["HERSIR_SOCKET", "HERSIR_TOKEN", "GIZAI_SOCKET", "GIZAI_TOKEN"] {
        c.env_remove(n);
    }
    c.args(args).stdin(Stdio::null()).output().unwrap()
}

#[test]
fn help_prints_the_usage_names_no_hook_or_status_line_and_exits_0() {
    let o = shim(&["--help"]);
    assert!(o.status.success(), "{:?}", o.status);
    let out = String::from_utf8(o.stdout).unwrap();
    assert!(out.starts_with("hersir-mcp connects a coding CLI to Hersir's tools."), "{out}");
    assert!(out.contains("Usage:"), "{out}");
    for line in ["\n  hersir-mcp            for a chat turn of the Chief", "\n  hersir-mcp --desktop  for Claude Desktop", "\n  hersir-mcp --help     prints this"] {
        assert!(out.contains(line), "{line:?} in {out}");
    }
    for gone in ["--hook", "--status-line", "hook", "status line", "terminal"] {
        assert!(!out.contains(gone), "{gone:?} in {out}");
    }
    assert!(o.stderr.is_empty(), "{}", String::from_utf8_lossy(&o.stderr));
}

#[test]
fn h_is_help_too_and_help_wins_over_the_other_arguments() {
    let help = shim(&["--help"]).stdout;
    for args in [&["-h"][..], &["--desktop", "--help"], &["--hook", "config.json", "-h"], &["--status-line", "--help"]] {
        let o = shim(args);
        assert!(o.status.success(), "{args:?}: {:?}", o.status);
        assert_eq!(o.stdout, help, "{args:?}");
    }
}

#[test]
fn hook_and_status_line_are_no_modes_any_more_without_hersir_they_fail_as_the_plain_shim_does() {
    let plain = shim(&[]);
    assert!(!plain.status.success());
    let said = String::from_utf8(plain.stderr.clone()).unwrap();
    assert!(said.contains("HERSIR_SOCKET and HERSIR_TOKEN (or GIZAI_SOCKET and GIZAI_TOKEN) must be set"), "{said}");
    for args in [&["--hook", "config.json"][..], &["--status-line", "config.json"]] {
        let o = shim(args);
        assert_eq!(o.status.code(), plain.status.code(), "{args:?}");
        assert!(o.stdout.is_empty(), "{args:?}: no hook answer or status line: {}", String::from_utf8_lossy(&o.stdout));
        assert_eq!(o.stderr, plain.stderr, "{args:?}");
    }
}
