//! GA-380 QA (GA-375's #5): a file from a host on a device. Which names can run programs (`files::can_run`, the card's
//! 21 types on every system, ignoring case), the system's mark for a downloaded file (`files::mark_downloaded`: macOS's
//! `com.apple.quarantine`, Windows' `Zone.Identifier`, checked on the system that has it) and no right to run. The end to
//! end flow is in remote_files_flow_test.rs.
use std::path::Path;

use gizai_lib::remote::files;

/// The card's list, word for word.
const CARD: [&str; 21] = [
    ".app", ".command", ".terminal", ".tool", ".workflow", ".pkg", ".sh", ".exe", ".bat", ".cmd", ".com", ".ps1", ".vbs", ".js",
    ".msi", ".lnk", ".scr", ".hta", ".desktop", ".appimage", ".run",
];

#[test]
fn the_types_that_can_run_are_the_cards_on_every_system_ignoring_case() {
    let ours: Vec<String> = files::RUNNABLE.iter().map(|e| format!(".{e}")).collect();
    assert_eq!(ours, CARD, "the card's list, in its order");
    for ext in CARD {
        for name in [format!("report{ext}"), format!("report{}", ext.to_uppercase()), format!("Report.PDF{ext}"),
                     format!("a b{}", ext.chars().enumerate().map(|(i, c)| if i % 2 == 1 { c.to_ascii_uppercase() } else { c }).collect::<String>())] {
            assert!(files::can_run(&name), "{name}");
        }
        // as Windows reads a name: trailing dots and spaces don't count
        assert!(files::can_run(&format!("x{ext}.")), "{ext}.");
        assert!(files::can_run(&format!("x{ext} . ")), "{ext} . ");
    }
    for name in ["report.pdf", "notes.txt", "photo.PNG", "archive.zip", "report.bat.pdf", "bat", "readme", "x.jsx", "x.json", "x.shtml",
                 "x.application", "x.exe_", "x.command.txt", ""] {
        assert!(!files::can_run(name), "{name}");
    }
}

#[test]
fn a_name_that_is_only_a_type_that_can_run_can_run() {
    // Windows reads ".bat" as a batch file and ".exe" as a program: a name's extension is after its last dot, even the
    // first character. A host can name its file so (safe_name keeps a leading dot).
    assert_eq!(files::safe_name(".bat"), ".bat");
    for name in [".bat", ".exe", ".cmd", ".ps1", ".lnk", ".desktop", ".command", ".BAT", ".exe."] {
        assert!(files::can_run(name), "{name}");
    }
    // dots before the type don't hide it; a name of dots and spaces only has no type
    for name in ["..bat", "...exe", "a..cmd", ". .ps1", "x. .desktop"] {
        assert!(files::can_run(name), "{name}");
    }
    for name in [".", "..", "...", ". .", " "] {
        assert!(!files::can_run(name), "{name:?}");
    }
}

#[test]
fn what_can_run_is_judged_on_the_name_as_saved_which_is_cut_to_200_characters() {
    // a host's 'aaa….bat.pdf' looks like a PDF, but safe_name keeps 200 characters: 'aaa….bat'
    let host = format!("{}.bat.pdf", "a".repeat(196));
    assert!(!files::can_run(&host));
    let saved = files::safe_name(&host);
    assert_eq!(saved, format!("{}.bat", "a".repeat(196)));
    assert!(files::can_run(&saved));
}

#[test]
fn the_marks_for_a_downloaded_file_are_the_systems_own() {
    // macOS: flags 0081 (downloaded), the time in seconds in hex, the agent, no event id
    assert_eq!(files::quarantine_value(0x6a1b_2c3d), "0081;6a1b2c3d;Hersir;");
    assert_eq!(files::quarantine_value(0), "0081;00000000;Hersir;");
    // Windows: the Internet zone
    assert_eq!(files::ZONE_IDENTIFIER, "[ZoneTransfer]\r\nZoneId=3\r\n");
}

#[test]
fn mark_downloaded_takes_away_the_right_to_run_and_leaves_the_systems_mark() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("setup.sh");
    std::fs::write(&path, "#!/bin/sh\necho ran\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o777)).unwrap();
    }
    assert_eq!(files::download_mark(&path), None, "no mark before");
    files::mark_downloaded(&path).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "#!/bin/sh\necho ran\n", "the bytes are as they were");
    marked(&path);
    // a file whose mark is there already gets it again without an error
    files::mark_downloaded(&path).unwrap();
    marked(&path);
}

fn marked(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(path).unwrap().permissions().mode() & 0o777, 0o600, "read and write for this user only");
    }
    #[cfg(target_os = "macos")]
    {
        let mark = files::download_mark(path).expect("com.apple.quarantine");
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        let parts: Vec<&str> = mark.split(';').collect();
        assert_eq!((parts.len(), parts[0], parts[2], parts[3]), (4, "0081", "Hersir", ""), "{mark}");
        let at = u64::from_str_radix(parts[1], 16).unwrap();
        assert!(at <= secs && secs - at < 600, "{mark}: the time now");
    }
    #[cfg(windows)]
    assert_eq!(files::download_mark(path).as_deref(), Some(files::ZONE_IDENTIFIER));
    #[cfg(not(any(target_os = "macos", windows)))]
    assert_eq!(files::download_mark(path), None, "Linux has no such mark");
}
