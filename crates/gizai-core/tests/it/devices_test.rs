//! GA-386 QA: this computer's name in the core (`gizai_core::devices`, `Db::open`). A new install gets the computer's own
//! name (on Linux its host name, as the kernel has it), never "this machine"; an install still named "this machine" (or
//! nothing) gets it at its next start, and a name the person set stays; a typed name is trimmed and 1 to 60 characters,
//! anything else refused with its sentence and nothing changed. The test without `$HOSTNAME` is
//! tests/device_name_without_hostname_test.rs (it changes the environment, so it is a program of its own).
use gizai_core::db::Db;
use gizai_core::devices::{self, NAME_CONTROL, NAME_EMPTY, NAME_TOO_LONG};

/// The `devices` rows: (name, is_self).
fn rows(db: &Db) -> Vec<(String, i64)> {
    db.read(|c| {
        let mut st = c.prepare("SELECT name, is_self FROM devices ORDER BY created_at")?;
        let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v)
    }).unwrap()
}

fn self_name(db: &Db) -> String {
    devices::this_name(db).expect("this computer's row")
}

fn set_self_name(db: &Db, name: &str) {
    let name = name.to_string();
    db.write(None, move |w| {
        w.conn().execute("UPDATE devices SET name = ?1 WHERE is_self = 1", [&name])?;
        Ok(())
    }).unwrap();
}

/// The name a new install should get on this computer, worked out without `gizai_core::devices`.
fn expected_name() -> Option<String> {
    let unnamed = |n: &str| n.is_empty() || ["localhost", "localhost.localdomain", "(none)"].iter().any(|x| n.eq_ignore_ascii_case(x));
    #[cfg(target_os = "linux")]
    {
        let kernel = std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default().trim().to_string();
        if !unnamed(&kernel) {
            return Some(kernel.chars().take(60).collect());
        }
        let file = std::fs::read_to_string("/etc/hostname").unwrap_or_default();
        let first = file.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#')).unwrap_or("").to_string();
        return Some(if unnamed(&first) { "Hersir on Linux".into() } else { first.chars().take(60).collect() });
    }
    #[cfg(windows)]
    {
        let n = std::env::var("COMPUTERNAME").unwrap_or_default().trim().to_string();
        return Some(if unnamed(&n) { "Hersir on Windows".into() } else { n.chars().take(60).collect() });
    }
    #[allow(unreachable_code)]
    {
        let _ = unnamed;
        None
    }
}

#[test]
fn a_new_install_is_named_after_the_computer_never_this_machine() {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(&dir.path().join("gizai.db")).unwrap();
    let all = rows(&db);
    assert_eq!(all.len(), 1, "{all:?}");
    let (name, is_self) = all[0].clone();
    assert_eq!(is_self, 1);
    assert_ne!(name, "this machine");
    assert!(!name.trim().is_empty() && name.chars().count() <= 60, "{name:?}");
    assert_eq!(name, devices::new_name());
    if let Some(want) = expected_name() {
        assert_eq!(name, want, "the computer's own name");
    }
    #[cfg(target_os = "macos")]
    {
        // the Computer Name, as System Settings → General → Sharing shows it
        let out = std::process::Command::new("/usr/sbin/scutil").args(["--get", "ComputerName"]).output().unwrap();
        let computer = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if out.status.success() && !computer.is_empty() {
            assert_eq!(name, computer.chars().take(60).collect::<String>());
        }
    }
    // in memory too (the tests' own databases)
    assert_eq!(self_name(&Db::open_in_memory().unwrap()), name);
}

#[test]
fn an_install_named_this_machine_or_nothing_gets_the_real_name_at_its_next_start_and_a_name_the_person_set_stays() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gizai.db");
    let real = devices::new_name();
    let id = Db::open(&path).unwrap().device_id().to_string();
    for (before, after) in [("this machine", real.as_str()), ("", real.as_str()), ("  this machine  ", real.as_str()), ("Jeffrey's MacBook", "Jeffrey's MacBook"),
                            ("Hersir on Linux", "Hersir on Linux"), ("This Machine", "This Machine"), ("this machine 2", "this machine 2")] {
        set_self_name(&Db::open(&path).unwrap(), before);
        let db = Db::open(&path).unwrap();
        assert_eq!(self_name(&db), after, "named {before:?} before the start");
        assert_eq!(db.device_id(), id, "the same computer");
        assert_eq!(rows(&db).len(), 1);
    }
    // another computer's row named "this machine" (a restored snapshot's) isn't this computer's, and keeps its name
    let db = Db::open(&path).unwrap();
    db.write(None, |w| {
        w.conn().execute("INSERT INTO devices(id, created_at, name, is_self) VALUES ('other', 1, 'this machine', 0)", [])?;
        Ok(())
    }).unwrap();
    drop(db);
    let db = Db::open(&path).unwrap();
    assert!(rows(&db).contains(&("this machine".to_string(), 0)), "{:?}", rows(&db));
}

#[test]
fn a_typed_name_is_trimmed_and_1_to_60_characters_and_anything_else_is_refused_and_changes_nothing() {
    let db = Db::open_in_memory().unwrap();
    set_self_name(&db, "PC");
    let refused = |typed: &str| devices::rename(&db, typed).unwrap_err().to_string();
    let (x61, e61) = ("x".repeat(61), "é".repeat(61));
    for (typed, why) in [("", NAME_EMPTY), ("   ", NAME_EMPTY), ("\t", NAME_EMPTY), (x61.as_str(), NAME_TOO_LONG), (e61.as_str(), NAME_TOO_LONG),
                         ("Mac\nBook", NAME_CONTROL), ("Mac\tBook", NAME_CONTROL), ("Mac\u{7}Book", NAME_CONTROL)] {
        let said = refused(typed);
        assert!(said.ends_with(why), "{typed:?}: {said}");
        assert_eq!(self_name(&db), "PC", "{typed:?} changed nothing");
    }
    assert_eq!(NAME_EMPTY, "Type a name for this computer.");
    assert_eq!(NAME_TOO_LONG, "A computer's name can be at most 60 characters.");
    assert_eq!(devices::NAME_MAX, 60);

    assert_eq!(devices::rename(&db, "  MacBook  ").unwrap(), ("MacBook".to_string(), true));
    assert_eq!(self_name(&db), "MacBook");
    assert_eq!(devices::rename(&db, "MacBook").unwrap(), ("MacBook".to_string(), false), "the same name: nothing changed");
    let sixty = "y".repeat(60);
    assert_eq!(devices::rename(&db, &format!(" {sixty} ")).unwrap().0, sixty);
    let accents = "é".repeat(60);
    assert_eq!(devices::rename(&db, &accents).unwrap().0, accents, "60 characters, not bytes");
    assert_eq!(self_name(&db), accents);
    // a name the person set stays at the next start, even one Hersir could have given
    assert!(!devices::needs_name(&accents));
    assert!(!devices::needs_name("Hersir on Linux"));
}

#[test]
fn the_systems_name_is_kept_trimmed_and_cut_and_localhost_or_none_count_as_no_name() {
    assert_eq!(devices::usable("  studio-pc\n").as_deref(), Some("studio-pc"));
    assert_eq!(devices::usable("pc\u{0}").as_deref(), Some("pc"));
    assert_eq!(devices::usable(&"z".repeat(80)).map(|n| n.chars().count()), Some(60));
    for none in ["", "   ", "localhost", "LOCALHOST", "localhost.localdomain", "(none)"] {
        assert_eq!(devices::usable(none), None, "{none:?}");
    }
    assert_eq!(devices::from_hostname_file("# set by the installer\n\n  arch-box  \nignored\n").as_deref(), Some("arch-box"));
    assert_eq!(devices::from_hostname_file(""), None);
    assert_eq!(devices::from_hostname_file("localhost\n"), None);
    let system = match std::env::consts::OS {
        "linux" => "Linux",
        "macos" => "macOS",
        "windows" => "Windows",
        other => other,
    };
    assert_eq!(devices::fallback_name(), format!("Hersir on {system}"));
    assert!(devices::needs_name("this machine") && devices::needs_name("") && devices::needs_name("   "));
}
