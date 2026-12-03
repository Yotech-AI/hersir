// GA-386 QA: an app started from the desktop gets no $HOSTNAME, and before GA-386 its computer was then called "this
// machine". A new install, and one still named "this machine", now get the computer's own name whatever $HOSTNAME says.
// One test in its own program: it changes the environment, which the whole process shares.
use gizai_core::db::Db;
use gizai_core::devices;

fn self_name(db: &Db) -> String {
    devices::this_name(db).expect("this computer's row")
}

#[test]
fn without_hostname_a_new_install_and_one_named_this_machine_get_the_computers_own_name() {
    // SAFETY: the only test in this program, so no other thread reads the environment meanwhile.
    unsafe { std::env::remove_var("HOSTNAME") };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gizai.db");
    let name = self_name(&Db::open(&path).unwrap());
    assert_ne!(name, "this machine");
    assert!(!name.trim().is_empty(), "{name:?}");
    #[cfg(target_os = "linux")]
    {
        // the kernel's host name, which `gethostname` gives (or /etc/hostname, or "Hersir on Linux" when there is none)
        let kernel = std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap().trim().to_string();
        if !kernel.is_empty() && !["localhost", "localhost.localdomain", "(none)"].contains(&kernel.as_str()) {
            assert_eq!(name, kernel.chars().take(60).collect::<String>());
        } else {
            assert!(name == "Hersir on Linux" || std::fs::read_to_string("/etc/hostname").unwrap_or_default().contains(&name), "{name:?}");
        }
    }

    // an install from before GA-386 named "this machine" gets it at its next start
    let db = Db::open(&path).unwrap();
    db.write(None, |w| {
        w.conn().execute("UPDATE devices SET name = 'this machine' WHERE is_self = 1", [])?;
        Ok(())
    }).unwrap();
    drop(db);
    assert_eq!(self_name(&Db::open(&path).unwrap()), name);
    // and restore's fallback name is the same one
    assert_eq!(devices::new_name(), name);
}
