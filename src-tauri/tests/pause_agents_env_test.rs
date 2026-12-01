// HERSIR_PAUSE_AGENTS=1 starts Hersir with its agents paused (Settings → Agents), for a test Hersir on real
// repositories (scripts/try-setup.sh). It pauses at every start with it, also after you resumed them; 0 or unset
// leaves the setting as it is. The environment belongs to the whole process, so this file has a single test.
#[path = "support/data_lock.rs"]
mod data_lock;
use std::sync::Arc;

use gizai_core::settings;
use gizai_lib::runs;

#[test]
fn hersir_pause_agents_1_starts_with_the_agents_paused() {
    assert_eq!(runs::PAUSE_ENV, "HERSIR_PAUSE_AGENTS");
    unsafe { std::env::remove_var("GIZAI_PAUSE_AGENTS") };
    let tmp = tempfile::tempdir().unwrap();
    let paused_with = |value: Option<&str>, name: &str| -> bool {
        unsafe {
            match value {
                Some(v) => std::env::set_var(runs::PAUSE_ENV, v),
                None => std::env::remove_var(runs::PAUSE_ENV),
            }
        }
        data_lock::released_blocking(&tmp.path().join(name));
        let st = gizai_lib::open_state(tmp.path().join(name), Arc::new(|_| {})).unwrap();
        settings::get::<bool>(&st.db, "agents_paused").unwrap().unwrap_or(false)
    };
    assert!(!paused_with(None, "unset"), "unset: agents take cards");
    assert!(!paused_with(Some("0"), "zero"));
    assert!(!paused_with(Some("yes"), "yes"), "only 1 pauses");
    assert!(paused_with(Some("1"), "one"), "1 pauses them");
    assert!(paused_with(Some(" 1\n"), "one-spaced"), "trimmed");

    // Resumed in Settings, then started again with it: paused again. Started without it: as you left it.
    let resume = |name: &str| {
        data_lock::released_blocking(&tmp.path().join(name));
        let st = gizai_lib::open_state(tmp.path().join(name), Arc::new(|_| {})).unwrap();
        settings::set(&st.db, "agents_paused", &false).unwrap();
    };
    resume("one");
    assert!(paused_with(Some("1"), "one"), "paused at every start with it");
    resume("one");
    assert!(!paused_with(None, "one"), "without it, the setting stays as you left it");
    unsafe { std::env::remove_var(runs::PAUSE_ENV) };
}
