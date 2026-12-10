//! Gizai's own update, end to end without GitHub and without a real install: a scratch folder holds the data, an
//! "installed" Gizai (a stub that says it is this version) in <prefix>/lib/gizai, a local repository with the release
//! tag v9.9.9 whose install.sh is a stub, and a file shaped like GitHub's latest-release answer. Files in control/
//! make the stub fail where a test wants it to. GA-253: the release's files (SHA256SUMS, hersir-9.9.9.sig and a
//! ready-made build) are at file:// addresses in <t>/release, signed with a throwaway key made for the test, which
//! HERSIR_RELEASE_SIGNERS (Source::with_signers) holds; never with Hersir's own keys.
// Linux and macOS only: these tests run shell or Python scripts as fake programs, which Windows can't start.
#![cfg(unix)]
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use gizai_core::settings;
use gizai_lib::AppState;
use gizai_lib::runs::Note;
use gizai_lib::update::{self, LastCheck, Source, UpdateStatus, VERSION};

fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git").args(args).current_dir(dir).output().unwrap();
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8(o.stdout).unwrap().trim().to_string()
}

/// Writes an executable script through a child sh, so this process never holds it open for writing ("Text file busy").
fn write_script(path: &Path, script: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut sh = Command::new("sh").args(["-c", r#"cat > "$1" && chmod 755 "$1""#, "sh"]).arg(path).stdin(Stdio::piped()).spawn().unwrap();
    sh.stdin.take().unwrap().write_all(script.as_bytes()).unwrap();
    assert!(sh.wait().unwrap().success(), "can't write {}", path.display());
}

/// The release's install.sh: --build-only makes target/release/gizai (a stub that says it is 9.9.9, or what
/// control/built-version says), --skip-build checks the data was backed up first, then installs it into
/// $GIZAI_PREFIX/lib/gizai the way install.sh does (a temporary name, then a rename).
const RELEASE_INSTALL_SH: &str = r#"set -e
T='@T@'; C="$T/control"; M="$T/marks"
case "$1" in
  --build-only)
    echo "nice=$(nice 2>/dev/null || ps -o nice= -p $$ | tr -d ' ')" > "$M/build"
    [ -f "$C/build-secs" ] && sleep "$(cat "$C/build-secs")"
    if [ -f "$C/fail-build" ]; then echo "error[E0425]: cannot find value (a fake build failure)" >&2; exit 101; fi
    v=9.9.9; [ -f "$C/built-version" ] && v="$(cat "$C/built-version")"
    mkdir -p target/release
    printf '#!/bin/sh\n[ "$1" = --version ] && echo "gizai %s"\nexit 0\n' "$v" > target/release/gizai
    printf '#!/bin/sh\nexit 0\n' > target/release/gizai-mcp
    chmod 755 target/release/gizai target/release/gizai-mcp
    echo "Built gizai $v"
    ;;
  --skip-build)
    ls "$T/data/backups" 2>/dev/null | grep -q '^hersir-before-update-' || { echo "no backup of the data before installing" >&2; exit 9; }
    echo "prefix=$GIZAI_PREFIX" > "$M/install"
    echo "xdg=$XDG_DATA_HOME" >> "$M/install"
    if [ -f "$C/fail-install" ]; then echo "Could not copy Gizai into $GIZAI_PREFIX/lib/gizai, so nothing was installed." >&2; exit 1; fi
    L="$GIZAI_PREFIX/lib/gizai"; mkdir -p "$L"
    cp target/release/gizai "$L/.gizai.new.$$" && mv -f "$L/.gizai.new.$$" "$L/gizai"
    printf '#!/bin/sh\nexec "$(dirname "$0")/gizai" "$@"\n' > "$L/.launch.new.$$" && chmod 755 "$L/.launch.new.$$" && mv -f "$L/.launch.new.$$" "$L/gizai-launch"
    if [ -f "$C/fail-after" ]; then echo "install: cannot create the icons" >&2; exit 1; fi
    echo "Done: gizai"
    ;;
esac
"#;

struct Scratch {
    _tmp: tempfile::TempDir,
    t: PathBuf,
    st: AppState,
    notes: Arc<AtomicUsize>,
    prefix: PathBuf,
}

impl Scratch {
    fn control(&self, name: &str, text: &str) {
        std::fs::write(self.t.join("control").join(name), text).unwrap();
    }
    fn uncontrol(&self, name: &str) {
        let _ = std::fs::remove_file(self.t.join("control").join(name));
    }
    fn installed(&self) -> PathBuf {
        self.prefix.join("lib/gizai/gizai")
    }
    fn installed_says(&self) -> String {
        String::from_utf8(Command::new(self.installed()).arg("--version").output().unwrap().stdout).unwrap().trim().to_string()
    }
    fn backups(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(self.t.join("data/backups")).map(|d| {
            d.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.starts_with("hersir-before-update-")).collect()
        }).unwrap_or_default();
        v.sort();
        v
    }
}

/// A scratch Gizai "installed" in <t>/home/.local, its data in <t>/data, and the release v9.9.9 at <t>/fake-repo
/// (its Cargo.toml says `cargo_version`).
fn scratch(cargo_version: &str) -> Scratch {
    let tmp = tempfile::tempdir().unwrap();
    let t = tmp.path().canonicalize().unwrap();
    for d in ["control", "marks", "fake-repo"] {
        std::fs::create_dir_all(t.join(d)).unwrap();
    }
    let repo = t.join("fake-repo");
    git(&repo, &["init", "-q", "-b", "production"]);
    std::fs::write(repo.join("Cargo.toml"), format!("[workspace]\nmembers = []\n\n[workspace.package]\nversion = \"{cargo_version}\"\n")).unwrap();
    std::fs::write(repo.join("install.sh"), RELEASE_INSTALL_SH.replace("@T@", &t.display().to_string())).unwrap();
    std::fs::write(repo.join(".gitignore"), "target/\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "-m", "release 9.9.9"]);
    git(&repo, &["tag", "v9.9.9"]);

    let prefix = t.join("home/.local");
    write_script(&prefix.join("lib/gizai/gizai"), &format!("#!/bin/sh\n[ \"$1\" = --version ] && echo 'gizai {VERSION}'\nexit 0\n"));
    write_script(&prefix.join("lib/gizai/gizai-launch"), "#!/bin/sh\nexec \"$(dirname \"$0\")/gizai\" \"$@\"\n");

    let notes = Arc::new(AtomicUsize::new(0));
    let counter = notes.clone();
    let st = gizai_lib::open_state(t.join("data"), Arc::new(move |n| {
        if matches!(n, Note::UpdateChanged) {
            counter.fetch_add(1, Ordering::SeqCst);
        }
    })).unwrap();
    // GA-253: releases are checked with a throwaway key made for this test (HERSIR_RELEASE_SIGNERS), never Hersir's own
    st.updates.set_source(Source::new(&repo.display().to_string(), Some(format!("file://{}", t.join("latest.json").display())))
        .with_signers(Some(t.join("signers"))));
    st.updates.set_exe(Some(prefix.join("lib/gizai/gizai")));
    let s = Scratch { _tmp: tmp, t, st, notes, prefix };
    s.keygen("throwaway");
    std::fs::write(s.t.join("signers"), format!("hersir-release namespaces=\"hersir-release\" {}", std::fs::read_to_string(s.t.join("keys/throwaway.pub")).unwrap())).unwrap();
    // signed, without a ready-made build: the update builds it from source, as before GA-253
    s.publish(&[SUMS, SIG], None, "throwaway");
    s
}

// ---------- GA-253: the fake release's files ----------

const SUMS: &str = "SHA256SUMS";
const SIG: &str = "hersir-9.9.9.sig";

impl Scratch {
    /// A new ed25519 key without a passphrase at <t>/keys/<name>.
    fn keygen(&self, name: &str) {
        let keys = self.t.join("keys");
        std::fs::create_dir_all(&keys).unwrap();
        let o = Command::new("ssh-keygen").args(["-q", "-t", "ed25519", "-N", "", "-C", name, "-f"]).arg(keys.join(name)).stdin(Stdio::null()).output().unwrap();
        assert!(o.status.success(), "ssh-keygen: {}", String::from_utf8_lossy(&o.stderr));
    }

    /// The commit the tag v9.9.9 points to in the fake repository.
    fn commit(&self) -> String {
        git(&self.t.join("fake-repo"), &["rev-parse", "v9.9.9^{commit}"])
    }

    /// This system's ready-made build of 9.9.9 in <t>/release, as the release workflow packs it: target/release/hersir
    /// (which says it is 9.9.9 and that it is the ready-made build) and hersir-mcp. Its name, or None on a system without
    /// ready-made builds.
    fn archive(&self) -> Option<String> {
        let name = gizai_agents::update::build_name("9.9.9")?;
        let build = self.t.join("ready");
        write_script(&build.join("target/release/hersir"), "#!/bin/sh\n# the ready-made build\n[ \"$1\" = --version ] && echo 'hersir 9.9.9'\nexit 0\n");
        write_script(&build.join("target/release/hersir-mcp"), "#!/bin/sh\nexit 0\n");
        std::fs::create_dir_all(self.t.join("release")).unwrap();
        let o = Command::new("tar").arg("-czf").arg(self.t.join("release").join(&name)).arg("-C").arg(&build)
            .args(["target/release/hersir", "target/release/hersir-mcp"]).output().unwrap();
        assert!(o.status.success(), "tar: {}", String::from_utf8_lossy(&o.stderr));
        Some(name)
    }

    /// Publishes the release v9.9.9 as the check finds it: <t>/release gets SHA256SUMS (with `sum` for the ready-made
    /// build instead of its own sha256, when given) and hersir-9.9.9.sig by the key <t>/keys/<key> over the tag's commit
    /// now, and latest.json lists the files `assets` there, at file:// addresses.
    fn publish(&self, assets: &[&str], sum: Option<&str>, key: &str) {
        let dir = self.t.join("release");
        std::fs::create_dir_all(&dir).unwrap();
        let mut sums = String::new();
        if let Some(name) = gizai_agents::update::build_name("9.9.9").filter(|n| dir.join(n).exists()) {
            let own = gizai_agents::update::sha256_file(&dir.join(&name)).unwrap();
            sums.push_str(&format!("{}  {name}\n", sum.unwrap_or(&own)));
        }
        sums.push_str(&format!("{}  hersir-9.9.9-some-other-system.tar.gz\n", "a".repeat(64)));
        std::fs::write(dir.join(SUMS), &sums).unwrap();
        let message = dir.join("message");
        std::fs::write(&message, format!("hersir v9.9.9 {}\n{sums}", self.commit())).unwrap();
        let _ = std::fs::remove_file(dir.join("message.sig"));
        let o = Command::new("ssh-keygen").args(["-q", "-Y", "sign", "-n", "hersir-release", "-f"]).arg(self.t.join("keys").join(key))
            .arg(&message).stdin(Stdio::null()).output().unwrap();
        assert!(o.status.success(), "ssh-keygen -Y sign: {}", String::from_utf8_lossy(&o.stderr));
        std::fs::rename(dir.join("message.sig"), dir.join(SIG)).unwrap();
        self.list(assets);
    }

    /// latest.json: the release v9.9.9 with the files `assets` in <t>/release attached.
    fn list(&self, assets: &[&str]) {
        let listed: Vec<String> = assets.iter().map(|n| {
            format!(r#"{{"name": "{n}", "state": "uploaded", "browser_download_url": "file://{}"}}"#, self.t.join("release").join(n).display())
        }).collect();
        std::fs::write(self.t.join("latest.json"), format!(r#"{{"tag_name": "v9.9.9", "name": "v9.9.9", "html_url": "https://github.com/Yotech-AI/hersir/releases/tag/v9.9.9",
            "published_at": "2026-10-07T12:00:00Z", "draft": false, "prerelease": false, "body": "- What changed", "assets": [{}]}}"#, listed.join(","))).unwrap();
    }
}

/// Waits until the update has ended, and returns how it ended.
fn wait_for_update(st: &AppState) -> UpdateStatus {
    let until = Instant::now() + Duration::from_secs(90);
    loop {
        let s = update::status(st);
        let job = s.job.as_ref().expect("an update");
        if !job.running() {
            return s;
        }
        assert!(Instant::now() < until, "the update is still at {} after 90 s", job.step);
        std::thread::sleep(Duration::from_millis(50));
    }
}

// ---------- where releases come from ----------

#[test]
fn releases_come_from_githubs_api_for_a_github_repository() {
    let gh = Source::new("https://github.com/Yotech-AI/hersir.git", None);
    assert_eq!(gh.releases_url.as_deref(), Some("https://api.github.com/repos/Yotech-AI/hersir/releases/latest"));
    let ssh = Source::new("git@github.com:someone/fork.git", None);
    assert_eq!(ssh.releases_url.as_deref(), Some("https://api.github.com/repos/someone/fork/releases/latest"));
    assert_eq!(Source::new("/srv/git/gizai", None).releases_url, None, "not on GitHub, and no URL given");
    let given = Source::new("/srv/git/gizai", Some("file:///tmp/latest.json".into()));
    assert_eq!(given.releases_url.as_deref(), Some("file:///tmp/latest.json"), "GIZAI_RELEASES_URL wins");
}

// GA-233: the repository is Yotech-AI/hersir now. GitHub forwards the old address, but the update asks the new one.
#[test]
fn gizais_own_releases_and_source_come_from_yotech_ai_hersir() {
    let own = Source::new(gizai_agents::update::REPO, None);
    assert_eq!(own.repo, "https://github.com/Yotech-AI/hersir.git");
    assert_eq!(own.releases_url.as_deref(), Some("https://api.github.com/repos/Yotech-AI/hersir/releases/latest"));
}

// ---------- the release check ----------

#[tokio::test]
async fn a_check_finds_a_newer_release_and_offers_it() {
    let s = scratch("9.9.9");
    let before = update::status(&s.st);
    assert_eq!(before.current, VERSION);
    assert!(before.auto_check, "on unless switched off");
    assert_eq!((before.checked_at, before.available.clone(), before.job.clone()), (None, None, None), "nothing checked yet");
    assert_eq!(before.install_to.as_deref(), Some(s.prefix.display().to_string().as_str()));
    assert_eq!(before.cannot_install, None);

    let after = update::check(&s.st).await;
    assert!(!after.checking, "the flag clears when the check ends");
    assert!(after.checked_at.is_some());
    assert_eq!(after.problem, None);
    let r = after.available.clone().expect("9.9.9 is offered");
    assert_eq!((r.version.as_str(), r.tag.as_str(), r.notes.as_deref()), ("9.9.9", "v9.9.9", Some("- What changed")));
    assert_eq!(after.latest, after.available);
    assert_eq!(after.installed, None, "the installed Hersir is still this version");
    assert!(s.notes.load(Ordering::SeqCst) >= 2, "the UI hears when the check starts and ends");
    assert_eq!(update::status(&s.st), after, "status says the same afterwards");
}

#[tokio::test]
async fn what_the_check_found_is_kept_so_the_notice_shows_from_the_start() {
    let s = scratch("9.9.9");
    update::check(&s.st).await;
    // a fresh start: a new Updates, on the same data
    let restarted = gizai_lib::update::Updates::new(Source::new("/nowhere", None), Some(s.installed()));
    let mut st2 = s.st.clone();
    st2.updates = Arc::new(restarted);
    let fresh = update::status(&st2);
    assert_eq!(fresh.available.map(|r| r.version).as_deref(), Some("9.9.9"));
    assert!(fresh.checked_at.is_some());
}

#[tokio::test]
async fn the_same_or_an_older_release_is_not_offered() {
    let s = scratch("9.9.9");
    for (tag, why) in [(format!("v{VERSION}"), "the same version"), ("v0.0.1".to_string(), "an older version")] {
        std::fs::write(s.t.join("latest.json"), format!(r#"{{"tag_name": "{tag}", "draft": false, "prerelease": false}}"#)).unwrap();
        let st = update::check(&s.st).await;
        assert_eq!(st.available, None, "{why}");
        assert_eq!(st.latest.map(|r| r.tag), Some(tag), "{why}: the latest release is still shown");
        assert_eq!(st.problem, None);
    }
}

#[tokio::test]
async fn a_check_that_doesnt_work_says_why_and_keeps_the_release_found_before() {
    let s = scratch("9.9.9");
    update::check(&s.st).await;
    std::fs::remove_file(s.t.join("latest.json")).unwrap();
    let st = update::check(&s.st).await;
    assert!(!st.checking);
    let p = st.problem.clone().expect("why the check didn't work");
    assert!(p.what.contains("Can't read"), "{p:?}");
    assert_eq!(st.available.map(|r| r.version).as_deref(), Some("9.9.9"), "the release found before stays offered");

    // a draft as the latest release is a problem too, and still keeps what was found before
    std::fs::write(s.t.join("latest.json"), r#"{"tag_name": "v10.0.0", "draft": true}"#).unwrap();
    let st = update::check(&s.st).await;
    assert!(st.problem.unwrap().what.contains("draft"));
    assert_eq!(st.available.map(|r| r.version).as_deref(), Some("9.9.9"));

    // once it works again the problem goes
    std::fs::write(s.t.join("latest.json"), r#"{"tag_name": "v9.9.9"}"#).unwrap();
    assert_eq!(update::check(&s.st).await.problem, None);
}

#[tokio::test]
async fn without_a_releases_url_the_check_says_what_to_set() {
    let s = scratch("9.9.9");
    s.st.updates.set_source(Source::new("/srv/git/gizai", None));
    let st = update::check(&s.st).await;
    let p = st.problem.expect("a problem");
    assert!(p.what.contains("doesn't know where"), "{p:?}");
    assert!(p.fix.unwrap().contains("HERSIR_RELEASES_URL"));
}

#[tokio::test]
async fn a_newer_version_installed_meanwhile_only_needs_a_restart() {
    let s = scratch("9.9.9");
    write_script(&s.installed(), "#!/bin/sh\n[ \"$1\" = --version ] && echo 'gizai 9.9.9'\nexit 0\n");
    let st = update::check(&s.st).await;
    assert_eq!(st.installed.as_deref(), Some("9.9.9"), "install.sh put 9.9.9 in place while this Gizai ran");
    assert!(update::restart_command(&s.st).is_ok(), "Restart is offered");
}

// ---------- Check for new releases (on or off) and when it asks ----------

#[tokio::test]
async fn the_automatic_check_can_be_switched_off_and_it_is_kept() {
    let s = scratch("9.9.9");
    assert!(update::auto_check(&s.st));
    let st = update::set_auto_check(&s.st, false).unwrap();
    assert!(!st.auto_check);
    assert!(!update::auto_check(&s.st));
    assert_eq!(settings::get::<bool>(&s.st.db, "update_auto_check").unwrap(), Some(false), "kept in settings");
    assert!(!update::tick(&s.st, gizai_core::ids::now_ms()).await, "switched off: the automatic check doesn't ask");
    assert_eq!(update::last_check(&s.st), None);
    // Check now still works with it off
    assert!(update::check(&s.st).await.available.is_some());
    assert!(update::set_auto_check(&s.st, true).unwrap().auto_check);
}

#[tokio::test]
async fn the_automatic_check_asks_every_six_hours_and_an_hour_after_a_failed_one() {
    let s = scratch("9.9.9");
    let hour = 60 * 60 * 1000_i64;
    let t0 = 1_800_000_000_000_i64;
    assert!(update::tick(&s.st, t0).await, "never checked: due at once");
    let set_last = |at: i64, failed: bool| {
        let last = LastCheck { at, latest: None, problem: failed.then(|| gizai_agents::connection::Problem::plain("no internet")) };
        settings::set(&s.st.db, "update_last_check", &last).unwrap();
    };
    set_last(t0, false);
    assert!(!update::tick(&s.st, t0 + 5 * hour).await, "five hours after a check that worked: not yet");
    assert!(update::tick(&s.st, t0 + 6 * hour).await, "six hours: due");
    set_last(t0, true);
    assert!(!update::tick(&s.st, t0 + hour - 1).await, "just under an hour after a failed check: not yet");
    assert!(update::tick(&s.st, t0 + hour).await, "an hour after a failed check: tried again");
    set_last(t0 + 10 * hour, false);
    assert!(update::tick(&s.st, t0).await, "a last check in the future (the clock went back) doesn't block checks");
    assert_eq!(update::FIRST_CHECK_AFTER, Duration::from_secs(20));
    assert_eq!(update::CHECK_EVERY, Duration::from_secs(6 * 60 * 60));
}

// ---------- Update to 9.9.9 ----------

#[tokio::test]
async fn an_update_builds_in_the_background_backs_up_installs_and_offers_a_restart() {
    let s = scratch("9.9.9");
    s.control("build-secs", "2");
    update::check(&s.st).await;
    let asked = Instant::now();
    let started = update::start(&s.st, "9.9.9").unwrap();
    assert!(asked.elapsed() < Duration::from_secs(1), "start returns at once ({:?}): Gizai stays usable", asked.elapsed());
    let job = started.job.clone().expect("an update runs");
    assert!(job.running() && job.version == "9.9.9" && job.unchanged, "{job:?}");
    // meanwhile the rest of Gizai answers
    assert!(update::status(&s.st).job.unwrap().running());
    assert!(gizai_core::settings::get::<bool>(&s.st.db, "update_auto_check").is_ok());
    // a second press while it runs leaves it to run
    assert!(update::start(&s.st, "9.9.9").unwrap().job.unwrap().running());

    let seen_build = {
        let until = Instant::now() + Duration::from_secs(30);
        loop {
            let step = update::status(&s.st).job.unwrap().step;
            if step == "build" { break true; }
            if !matches!(step.as_str(), "source") || Instant::now() > until { break false; }
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    assert!(seen_build, "the update shows its build step");

    let done = wait_for_update(&s.st);
    let job = done.job.clone().unwrap();
    assert_eq!(job.step, "installed", "{job:?}");
    assert_eq!(job.problem, None);
    assert!(job.ended_at.is_some());
    assert_eq!(s.installed_says(), "gizai 9.9.9", "9.9.9 is in place");
    assert_eq!(done.installed.as_deref(), Some("9.9.9"));

    // the data was backed up first (the stub's install refuses to run without it), into the data folder's backups/
    let backups = s.backups();
    assert_eq!(backups.len(), 1, "{backups:?}");
    assert_eq!(job.backup.as_deref(), Some(s.t.join("data/backups").join(&backups[0]).display().to_string().as_str()));
    // it built at low priority, and installed into this Gizai's prefix with the desktop entry under it
    let own_nice: i32 = own_nice();
    assert_eq!(std::fs::read_to_string(s.t.join("marks/build")).unwrap().trim(), format!("nice={}", (own_nice + 10).min(19)));
    let install = std::fs::read_to_string(s.t.join("marks/install")).unwrap();
    assert!(install.contains(&format!("prefix={}\n", s.prefix.display())) && install.contains(&format!("xdg={}\n", s.prefix.join("share").display())), "{install}");
    // the source and its build stay in the data folder for the next update
    assert!(s.t.join("data/update/source/target/release/gizai").exists());
    let log = std::fs::read_to_string(&job.log).unwrap();
    assert_eq!(Path::new(&job.log), s.t.join("data/update/update.log"));
    for line in ["== Updating Hersir", "$ git fetch --depth 1", "== Building 9.9.9", "$ ./install.sh --build-only", "Built gizai 9.9.9",
                 "== Backing up your data", "== Installing 9.9.9", "$ ./install.sh --skip-build", "== Installed 9.9.9. Restart Hersir to use it."] {
        assert!(log.contains(line), "the log has {line:?}:\n{log}");
    }
    // the restart: a shell that waits for this Gizai to quit, then starts the installed one with its launcher
    let restart = update::restart_command(&s.st).unwrap();
    let args: Vec<String> = restart.get_args().map(|a| a.to_string_lossy().to_string()).collect();
    assert_eq!(restart.get_program(), "sh");
    assert_eq!(args.last().map(String::as_str), Some(s.prefix.join("lib/gizai/gizai-launch").display().to_string().as_str()), "{args:?}");
    assert!(args.contains(&std::process::id().to_string()), "it waits for this process: {args:?}");
}

/// GA-248: a release's install.sh from 0.17.0 on: --build-only makes target/release/hersir (a stub that says it is
/// 9.9.9), --skip-build installs it the way install.sh does: into <prefix>/lib/gizai when an install from before 0.17.0
/// is there (lib/gizai/gizai), with gizai and gizai-launch as links to hersir and hersir-launch, else into
/// <prefix>/lib/hersir. The prefix comes as HERSIR_PREFIX (GIZAI_PREFIX before 0.17.0).
const HERSIR_INSTALL_SH: &str = r#"set -e
case "$1" in
  --build-only)
    mkdir -p target/release
    printf '#!/bin/sh\n[ "$1" = --version ] && echo "hersir 9.9.9"\nexit 0\n' > target/release/hersir
    printf '#!/bin/sh\nexit 0\n' > target/release/hersir-mcp
    chmod 755 target/release/hersir target/release/hersir-mcp
    echo "Built hersir 9.9.9"
    ;;
  --skip-build)
    P="$HERSIR_PREFIX"
    if [ -e "$P/lib/gizai/gizai" ] || [ -L "$P/lib/gizai/gizai" ]; then L="$P/lib/gizai" OLD=1; else L="$P/lib/hersir" OLD=0; fi
    mkdir -p "$L"
    cp target/release/hersir "$L/.hersir.new.$$" && mv -f "$L/.hersir.new.$$" "$L/hersir"
    printf '#!/bin/sh\nexec "$(dirname "$0")/hersir" "$@"\n' > "$L/.launch.new.$$" && chmod 755 "$L/.launch.new.$$" && mv -f "$L/.launch.new.$$" "$L/hersir-launch"
    if [ "$OLD" = 1 ]; then ln -sfn hersir "$L/gizai"; ln -sfn hersir-launch "$L/gizai-launch"; fi
    echo "Done: hersir 9.9.9"
    ;;
esac
"#;

/// GA-248: the scratch with the release's install.sh from 0.17.0 on, and Hersir (this version) installed in `lib`:
/// lib/hersir, Hersir's own layout, or lib/gizai, an install from before 0.17.0 that 0.17.0 updated where it is (gizai
/// and gizai-launch are links to hersir and hersir-launch there). The Hersir that runs is <lib>/hersir, as the
/// launcher starts it.
fn hersir_scratch(lib: &str) -> (Scratch, PathBuf) {
    let s = scratch("9.9.9");
    let repo = s.t.join("fake-repo");
    std::fs::write(repo.join("install.sh"), HERSIR_INSTALL_SH).unwrap();
    git(&repo, &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "-am", "release 9.9.9, with the hersir names"]);
    git(&repo, &["tag", "-f", "v9.9.9"]);
    // GA-253: the tag is on another commit now, so the release is signed again
    s.publish(&[SUMS, SIG], None, "throwaway");
    std::fs::remove_dir_all(s.prefix.join("lib/gizai")).unwrap();
    let lib = s.prefix.join(lib);
    write_script(&lib.join("hersir"), &format!("#!/bin/sh\n[ \"$1\" = --version ] && echo 'hersir {VERSION}'\nexit 0\n"));
    write_script(&lib.join("hersir-launch"), "#!/bin/sh\nexec \"$(dirname \"$0\")/hersir\" \"$@\"\n");
    if lib.ends_with("lib/gizai") {
        std::os::unix::fs::symlink("hersir", lib.join("gizai")).unwrap();
        std::os::unix::fs::symlink("hersir-launch", lib.join("gizai-launch")).unwrap();
    }
    s.st.updates.set_exe(Some(lib.join("hersir")));
    (s, lib)
}

fn says(program: &Path) -> String {
    String::from_utf8(Command::new(program).arg("--version").output().unwrap().stdout).unwrap().trim().to_string()
}

#[tokio::test]
async fn the_next_update_works_from_hersirs_own_layout_and_restarts_its_launcher() {
    let (s, lib) = hersir_scratch("lib/hersir");
    let st = update::check(&s.st).await;
    assert_eq!(st.install_to.as_deref(), Some(s.prefix.display().to_string().as_str()), "{st:?}");
    assert_eq!(st.available.map(|r| r.version).as_deref(), Some("9.9.9"));
    update::start(&s.st, "9.9.9").unwrap();
    let done = wait_for_update(&s.st);
    let job = done.job.clone().unwrap();
    assert_eq!(job.step, "installed", "{job:?}");
    assert_eq!(done.installed.as_deref(), Some("9.9.9"), "it reads lib/hersir/hersir --version");
    assert_eq!(says(&lib.join("hersir")), "hersir 9.9.9");
    assert!(!s.prefix.join("lib/gizai").exists(), "a new install gets no gizai names");
    let restart = update::restart_command(&s.st).unwrap();
    let args: Vec<String> = restart.get_args().map(|a| a.to_string_lossy().to_string()).collect();
    assert_eq!(args.last().map(String::as_str), Some(lib.join("hersir-launch").display().to_string().as_str()), "{args:?}");
}

#[tokio::test]
async fn the_next_update_works_from_an_install_from_before_0_17_0_and_restarts_hersir_launch_there() {
    let (s, lib) = hersir_scratch("lib/gizai");
    let st = update::check(&s.st).await;
    assert_eq!(st.install_to.as_deref(), Some(s.prefix.display().to_string().as_str()), "{st:?}");
    update::start(&s.st, "9.9.9").unwrap();
    let done = wait_for_update(&s.st);
    let job = done.job.clone().unwrap();
    assert_eq!(job.step, "installed", "{job:?}");
    assert_eq!(done.installed.as_deref(), Some("9.9.9"));
    for program in ["hersir", "gizai", "hersir-launch", "gizai-launch"] {
        assert_eq!(says(&lib.join(program)), "hersir 9.9.9", "{program} starts the new Hersir");
    }
    assert!(!s.prefix.join("lib/hersir").exists(), "updated where it is");
    let restart = update::restart_command(&s.st).unwrap();
    let args: Vec<String> = restart.get_args().map(|a| a.to_string_lossy().to_string()).collect();
    assert_eq!(args.last().map(String::as_str), Some(lib.join("hersir-launch").display().to_string().as_str()), "{args:?}");
}

#[tokio::test]
async fn an_update_is_offered_only_for_the_newer_release_the_check_found() {
    let s = scratch("9.9.9");
    let e = update::start(&s.st, "9.9.9").unwrap_err();
    assert!(e.contains("no newer release 9.9.9"), "not checked yet: {e}");
    update::check(&s.st).await;
    let e = update::start(&s.st, "9.9.8").unwrap_err();
    assert!(e.contains("9.9.8"), "{e}");
    assert!(update::status(&s.st).job.is_none(), "nothing started");
    assert!(update::restart_command(&s.st).is_err(), "nothing to restart into yet");
}

#[tokio::test]
async fn a_gizai_that_isnt_installed_never_installs_anything() {
    let s = scratch("9.9.9");
    let dev = s.t.join("checkout/target/release/gizai");
    s.st.updates.set_exe(Some(dev.clone()));
    let st = update::check(&s.st).await;
    assert!(st.available.is_some(), "it still says a release is out");
    assert_eq!(st.install_to, None);
    let why = st.cannot_install.expect("why it doesn't update itself");
    assert!(why.contains("not from an install") && why.contains(&dev.display().to_string()), "{why}");
    assert!(update::start(&s.st, "9.9.9").unwrap_err().contains("not from an install"));
    assert!(!s.t.join("data/update").exists(), "nothing was fetched or built");
    s.st.updates.set_exe(None);
    assert!(update::status(&s.st).cannot_install.unwrap().contains("can't tell where it runs from"));
}

#[tokio::test]
async fn a_failed_build_keeps_the_installed_gizai_and_says_why_and_try_again_works() {
    let s = scratch("9.9.9");
    s.control("fail-build", "");
    update::check(&s.st).await;
    let before = std::fs::metadata(s.installed()).unwrap().modified().unwrap();
    update::start(&s.st, "9.9.9").unwrap();
    let done = wait_for_update(&s.st);
    let job = done.job.clone().unwrap();
    assert_eq!(job.step, "failed");
    assert!(job.unchanged, "the installed Hersir is as it was");
    assert_eq!(job.problem.as_deref(), Some("./install.sh --build-only failed (exit code 101)"));
    assert!(job.output.as_deref().unwrap_or("").contains("a fake build failure"), "the end of what the build said: {job:?}");
    assert_eq!(s.installed_says(), format!("gizai {VERSION}"));
    assert_eq!(std::fs::metadata(s.installed()).unwrap().modified().unwrap(), before, "not touched");
    assert!(s.backups().is_empty(), "the backup comes after the build");
    assert!(!s.t.join("marks/install").exists(), "nothing was installed");
    assert!(std::fs::read_to_string(&job.log).unwrap().contains("== ./install.sh --build-only failed (exit code 101)"), "the log ends with why");
    assert_eq!(done.available.map(|r| r.version).as_deref(), Some("9.9.9"), "the release is still offered");
    assert_eq!(done.installed, None);
    assert!(update::restart_command(&s.st).is_err(), "no restart after a failed update");

    // Try again, now that the build works
    s.uncontrol("fail-build");
    update::start(&s.st, "9.9.9").unwrap();
    let job = wait_for_update(&s.st).job.unwrap();
    assert_eq!(job.step, "installed", "{job:?}");
    assert_eq!((job.problem, job.output), (None, None), "the old failure is gone");
    assert_eq!(s.installed_says(), "gizai 9.9.9");
}

#[tokio::test]
async fn an_install_that_fails_before_replacing_anything_keeps_the_installed_gizai() {
    let s = scratch("9.9.9");
    s.control("fail-install", "");
    update::check(&s.st).await;
    update::start(&s.st, "9.9.9").unwrap();
    let job = wait_for_update(&s.st).job.unwrap();
    assert_eq!(job.step, "failed");
    assert_eq!(job.problem.as_deref(), Some("./install.sh --skip-build failed (exit code 1)"));
    assert!(job.output.unwrap().contains("nothing was installed"));
    assert!(job.unchanged, "the installed version still says {VERSION}");
    assert_eq!(s.installed_says(), format!("gizai {VERSION}"));
    assert_eq!(s.backups().len(), 1, "the data was backed up before the install was tried");
    assert!(job.backup.is_some());
}

#[tokio::test]
async fn an_installer_that_fails_after_the_new_version_is_in_place_counts_as_installed() {
    let s = scratch("9.9.9");
    s.control("fail-after", "");
    update::check(&s.st).await;
    update::start(&s.st, "9.9.9").unwrap();
    let job = wait_for_update(&s.st).job.unwrap();
    assert_eq!(job.step, "installed", "{job:?}");
    let note = job.problem.expect("what the installer said");
    assert!(note.starts_with("9.9.9 is installed, but the installer said: ./install.sh --skip-build failed"), "{note}");
    assert!(update::restart_command(&s.st).is_ok());
}

#[tokio::test]
async fn an_installed_program_that_says_another_version_is_a_failure() {
    let s = scratch("9.9.9");
    s.control("built-version", "9.9.8");
    update::check(&s.st).await;
    update::start(&s.st, "9.9.9").unwrap();
    let job = wait_for_update(&s.st).job.unwrap();
    assert_eq!(job.step, "failed");
    assert_eq!(job.problem.as_deref(), Some("The installer finished, but the installed Hersir says it is version 9.9.8"));
    assert!(!job.unchanged, "what is installed is no longer the version that runs");
}

#[tokio::test]
async fn a_release_whose_source_says_another_version_is_not_built() {
    let s = scratch("9.9.8");
    update::check(&s.st).await;
    update::start(&s.st, "9.9.9").unwrap();
    let job = wait_for_update(&s.st).job.unwrap();
    assert_eq!(job.step, "failed");
    assert_eq!(job.problem.as_deref(), Some("The source of v9.9.9 says it is version 9.9.8, not 9.9.9, so Hersir doesn't install it"));
    assert!(job.unchanged);
    assert!(!s.t.join("marks/build").exists(), "nothing was built");
    assert_eq!(s.installed_says(), format!("gizai {VERSION}"));
}

#[tokio::test]
async fn a_release_whose_tag_is_gone_says_so() {
    let s = scratch("9.9.9");
    update::check(&s.st).await;
    git(&s.t.join("fake-repo"), &["tag", "-d", "v9.9.9"]);
    update::start(&s.st, "9.9.9").unwrap();
    let job = wait_for_update(&s.st).job.unwrap();
    assert_eq!(job.step, "failed");
    assert!(job.problem.as_deref().unwrap_or("").contains("has no tag v9.9.9"), "{job:?}");
    assert!(job.unchanged);
}

#[tokio::test]
async fn stop_ends_the_build_and_the_installed_gizai_stays() {
    let s = scratch("9.9.9");
    s.control("build-secs", "60");
    update::check(&s.st).await;
    update::start(&s.st, "9.9.9").unwrap();
    let until = Instant::now() + Duration::from_secs(30);
    while !s.t.join("marks/build").exists() {
        assert!(Instant::now() < until, "the build never started");
        std::thread::sleep(Duration::from_millis(20));
    }
    let asked = Instant::now();
    update::stop(&s.st);
    let done = wait_for_update(&s.st);
    assert!(asked.elapsed() < Duration::from_secs(15), "it stopped soon: {:?}", asked.elapsed());
    let job = done.job.unwrap();
    assert_eq!(job.step, "stopped", "{job:?}");
    assert_eq!(job.problem, None, "a stop isn't a failure");
    assert!(job.unchanged);
    assert!(s.backups().is_empty() && !s.t.join("marks/install").exists(), "no backup, no install");
    assert_eq!(s.installed_says(), format!("gizai {VERSION}"));
    assert!(std::fs::read_to_string(&job.log).unwrap().contains("== Stopped"));
    assert_eq!(done.available.map(|r| r.version).as_deref(), Some("9.9.9"), "it can be started again");
}

#[tokio::test]
async fn quitting_gizai_stops_an_update_that_builds() {
    let s = scratch("9.9.9");
    s.control("build-secs", "60");
    update::check(&s.st).await;
    update::start(&s.st, "9.9.9").unwrap();
    let until = Instant::now() + Duration::from_secs(30);
    while !s.t.join("marks/build").exists() {
        assert!(Instant::now() < until, "the build never started");
        std::thread::sleep(Duration::from_millis(20));
    }
    update::on_exit(&s.st);
    assert_eq!(wait_for_update(&s.st).job.unwrap().step, "stopped");
}

/// This process's niceness: what `nice` prints on Linux; macOS's BSD nice prints nothing without a command, so ps there.
fn own_nice() -> i32 {
    let nice = String::from_utf8(Command::new("nice").output().unwrap().stdout).unwrap();
    let nice = if nice.trim().is_empty() {
        String::from_utf8(Command::new("ps").args(["-o", "nice=", "-p", &std::process::id().to_string()]).output().unwrap().stdout).unwrap()
    } else {
        nice
    };
    nice.trim().parse().unwrap()
}

// ---------- GA-253: only a signed release, its signature first, then its ready-made build ----------

/// The release's install.sh for GA-253's tests: --build-only builds target/release/hersir from source (a stub that says
/// 9.9.9) and notes it in marks/build, --skip-build checks the data was backed up first, installs target/release/hersir
/// into $HERSIR_PREFIX/lib/hersir the way install.sh does (a temporary name, then a rename) and notes it in marks/install.
const READY_INSTALL_SH: &str = r#"set -e
T='@T@'; C="$T/control"; M="$T/marks"
case "$1" in
  --build-only)
    echo built > "$M/build"
    [ -f "$C/build-secs" ] && sleep "$(cat "$C/build-secs")"
    mkdir -p target/release
    printf '#!/bin/sh\n[ "$1" = --version ] && echo "hersir 9.9.9"\nexit 0\n' > target/release/hersir
    printf '#!/bin/sh\nexit 0\n' > target/release/hersir-mcp
    chmod 755 target/release/hersir target/release/hersir-mcp
    echo "Built hersir 9.9.9 from source"
    ;;
  --skip-build)
    ls "$T/data/backups" 2>/dev/null | grep -q '^hersir-before-update-' || { echo "no backup of the data before installing" >&2; exit 9; }
    L="$HERSIR_PREFIX/lib/hersir"; mkdir -p "$L"
    cp target/release/hersir "$L/.hersir.new.$$" && mv -f "$L/.hersir.new.$$" "$L/hersir"
    printf '#!/bin/sh\nexec "$(dirname "$0")/hersir" "$@"\n' > "$L/.launch.new.$$" && chmod 755 "$L/.launch.new.$$" && mv -f "$L/.launch.new.$$" "$L/hersir-launch"
    echo installed > "$M/install"
    echo "Done: hersir 9.9.9"
    ;;
esac
"#;

/// Hersir (this version) installed in <prefix>/lib/hersir, and the release v9.9.9 with READY_INSTALL_SH and this
/// system's ready-made build, signed with the throwaway key and listed with SHA256SUMS and its .sig. None on a system
/// without ready-made builds (an Intel Mac, Linux on arm64): those tests have nothing to check there.
fn ready_scratch() -> Option<(Scratch, PathBuf, String)> {
    gizai_agents::update::build_name("9.9.9")?;
    let (s, lib) = hersir_scratch("lib/hersir");
    let repo = s.t.join("fake-repo");
    std::fs::write(repo.join("install.sh"), READY_INSTALL_SH.replace("@T@", &s.t.display().to_string())).unwrap();
    git(&repo, &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "-am", "release 9.9.9, with marks"]);
    git(&repo, &["tag", "-f", "v9.9.9"]);
    let archive = s.archive().unwrap();
    s.publish(&[&archive, SUMS, SIG], None, "throwaway");
    Some((s, lib, archive))
}

fn log_of(st: &UpdateStatus) -> String {
    std::fs::read_to_string(&st.job.as_ref().unwrap().log).unwrap()
}

/// Waits until the update is at `step`; false when it ended or moved past it first.
fn wait_for_step(st: &AppState, step: &str) -> bool {
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        let job = update::status(st).job.unwrap();
        if job.step == step {
            return true;
        }
        if !job.running() || Instant::now() > until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[tokio::test]
async fn an_update_to_a_signed_release_installs_its_ready_made_build_without_building() {
    let Some((s, lib, archive)) = ready_scratch() else { return };
    let st = update::check(&s.st).await;
    let offered = st.available.clone().expect("a signed release is offered");
    assert!(offered.signed() && offered.asset(&archive).is_some(), "{offered:?}");
    assert_eq!(st.unsigned, None);
    update::start(&s.st, "9.9.9").unwrap();
    let done = wait_for_update(&s.st);
    let job = done.job.clone().unwrap();
    assert_eq!(job.step, "installed", "{job:?}\n{}", log_of(&done));
    assert_eq!((job.problem.as_deref(), job.from_source.as_deref()), (None, None), "it built nothing");
    assert!(!s.t.join("marks/build").exists(), "install.sh --build-only never ran, so neither did cargo or npm");
    assert!(s.t.join("marks/install").exists());
    assert_eq!(s.backups().len(), 1, "the data was backed up first");
    assert_eq!(says(&lib.join("hersir")), "hersir 9.9.9");
    assert!(std::fs::read_to_string(lib.join("hersir")).unwrap().contains("# the ready-made build"), "the ready-made build is what is installed");
    assert_eq!(done.installed.as_deref(), Some("9.9.9"));
    assert!(update::restart_command(&s.st).is_ok(), "Restart is offered");
    let log = log_of(&done);
    let at = |line: &str| log.find(line).unwrap_or_else(|| panic!("the log has {line:?}:\n{log}"));
    let order = [at("$ git fetch --depth 1"), at("== Checking the signature of v9.9.9 with the keys in HERSIR_RELEASE_SIGNERS"),
                 at(&format!("The tag v9.9.9 is commit {}", s.commit())), at("The signature checks: hersir-9.9.9.sig is by throwaway"),
                 at(&format!("== Downloading {archive}")), at(&format!("{archive}: its sha256 is")), at("as the release's SHA256SUMS says."),
                 at("Its target/release/hersir --version says 9.9.9."), at("== Backing up your data"), at("$ ./install.sh --skip-build"),
                 at("== Installed 9.9.9")];
    assert!(order.windows(2).all(|w| w[0] < w[1]), "in this order: {order:?}\n{log}");
    assert!(!log.contains("--build-only") && !log.contains("== Building"), "{log}");
    assert!(!s.t.join("data/update").join(&archive).exists(), "the archive went once unpacked");
}

#[tokio::test]
async fn a_release_without_its_signature_isnt_offered_and_says_not_signed_yet() {
    let s = scratch("9.9.9");
    s.list(&[SUMS]);
    let st = update::check(&s.st).await;
    assert_eq!(st.available, None, "not offered");
    assert_eq!(st.unsigned.as_ref().map(|r| r.tag.as_str()), Some("v9.9.9"), "Settings → Updates says it is out, not signed yet");
    assert_eq!(st.latest.as_ref().map(|r| r.version.as_str()), Some("9.9.9"));
    let e = update::start(&s.st, "9.9.9").unwrap_err();
    assert_eq!(e, "v9.9.9 is out, but not signed yet: try again in a few minutes.");
    assert!(update::status(&s.st).job.is_none() && !s.t.join("data/update").exists(), "nothing was fetched");
    // once it is signed, the next check offers it
    s.list(&[SUMS, SIG]);
    let st = update::check(&s.st).await;
    assert_eq!(st.available.map(|r| r.version).as_deref(), Some("9.9.9"));
    assert_eq!(st.unsigned, None);
}

/// Runs the update to v9.9.9 of `s`, which must fail on its signature, and checks nothing of it ran, nothing was
/// installed or backed up, and the problem says `why`.
async fn refused(s: &Scratch, lib: &Path, archive: &str, why: &str) {
    update::check(&s.st).await;
    let before = std::fs::read(lib.join("hersir")).unwrap();
    update::start(&s.st, "9.9.9").unwrap();
    let done = wait_for_update(&s.st);
    let job = done.job.clone().unwrap();
    let log = log_of(&done);
    assert_eq!(job.step, "failed", "{job:?}\n{log}");
    let problem = job.problem.clone().unwrap();
    assert!(problem.contains(why) && problem.ends_with("so Hersir doesn't install it"), "{problem}");
    assert!(!problem.contains('\n'), "one line: {problem}");
    assert!(job.unchanged, "the installed Hersir is as it was");
    assert_eq!(std::fs::read(lib.join("hersir")).unwrap(), before, "not touched");
    assert_eq!(says(&lib.join("hersir")), format!("hersir {VERSION}"));
    assert!(!s.t.join("marks/build").exists() && !s.t.join("marks/install").exists(), "nothing built or installed");
    assert!(s.backups().is_empty(), "no backup either");
    assert!(!log.contains(&format!("== Downloading {archive}")) && !s.t.join("data/update/source/target").exists(), "the ready-made build wasn't downloaded: {log}");
    assert!(log.contains("== Checking the signature of v9.9.9") && log.contains(&format!("== {problem}")), "the log shows the check and why: {log}");
    assert_eq!(done.installed, None);
}

#[tokio::test]
async fn a_signature_by_another_key_installs_nothing_and_says_why() {
    let Some((s, lib, archive)) = ready_scratch() else { return };
    s.keygen("other");
    s.publish(&[&archive, SUMS, SIG], None, "other");
    refused(&s, &lib, &archive, "hersir-9.9.9.sig is signed with a key that isn't one of Hersir's release keys (SHA256:").await;
}

#[tokio::test]
async fn a_changed_sha256sums_installs_nothing_and_says_why() {
    let Some((s, lib, archive)) = ready_scratch() else { return };
    // SHA256SUMS changed after it was signed: a sum for another archive
    let sums = std::fs::read_to_string(s.t.join("release").join(SUMS)).unwrap();
    std::fs::write(s.t.join("release").join(SUMS), sums.replace(&"a".repeat(64), &"b".repeat(64))).unwrap();
    refused(&s, &lib, &archive, "The signature of v9.9.9 doesn't check: the release's SHA256SUMS or the commit of its tag").await;
}

#[tokio::test]
async fn a_tag_on_another_commit_installs_nothing_and_says_why() {
    let Some((s, lib, archive)) = ready_scratch() else { return };
    let signed = s.commit();
    // the tag moved after the release was signed
    let repo = s.t.join("fake-repo");
    std::fs::write(repo.join("README.md"), "not what was signed\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "-m", "after the signature"]);
    git(&repo, &["tag", "-f", "v9.9.9"]);
    assert_ne!(s.commit(), signed);
    refused(&s, &lib, &archive, &format!("doesn't check: the release's SHA256SUMS or the commit of its tag ({}) isn't what was signed", &s.commit()[..12])).await;
}

#[tokio::test]
async fn with_hersirs_own_keys_a_release_signed_with_a_throwaway_key_installs_nothing() {
    let Some((s, lib, archive)) = ready_scratch() else { return };
    // no HERSIR_RELEASE_SIGNERS: the keys built into Hersir
    s.st.updates.set_source(Source::new(&s.t.join("fake-repo").display().to_string(), Some(format!("file://{}", s.t.join("latest.json").display()))));
    refused(&s, &lib, &archive, "isn't one of Hersir's release keys").await;
    assert!(log_of(&update::status(&s.st)).contains("== Checking the signature of v9.9.9 with Hersir's own release keys"));
}

/// Runs the update to v9.9.9 of `s`, which must build from source for `why`, and install that build.
async fn builds_from_source(s: &Scratch, lib: &Path, why: &str) {
    s.control("build-secs", "1");
    update::check(&s.st).await;
    update::start(&s.st, "9.9.9").unwrap();
    assert!(wait_for_step(&s.st, "build"), "it shows the build step");
    let mid = update::status(&s.st).job.unwrap();
    assert_eq!(mid.from_source.as_deref(), Some(why), "Settings → Updates says why it builds while it does");
    let done = wait_for_update(&s.st);
    let job = done.job.clone().unwrap();
    let log = log_of(&done);
    assert_eq!(job.step, "installed", "{job:?}\n{log}");
    assert_eq!(job.problem, None);
    assert_eq!(job.from_source.as_deref(), Some(why), "and still says so once it is installed");
    assert!(s.t.join("marks/build").exists(), "it built the source");
    assert!(s.t.join("marks/install").exists() && s.backups().len() == 1);
    assert!(!std::fs::read_to_string(lib.join("hersir")).unwrap().contains("ready-made"), "what it built is installed");
    assert_eq!(says(&lib.join("hersir")), "hersir 9.9.9");
    for line in ["The signature checks", &format!("== {why}"), "== Building 9.9.9", "$ ./install.sh --build-only", "== Installed 9.9.9"] {
        assert!(log.contains(line), "the log has {line:?}:\n{log}");
    }
}

#[tokio::test]
async fn with_a_good_signature_a_wrong_checksum_builds_from_source_and_says_why() {
    let Some((s, lib, archive)) = ready_scratch() else { return };
    s.publish(&[&archive, SUMS, SIG], Some(&"0".repeat(64)), "throwaway");
    builds_from_source(&s, &lib, &format!("{archive} doesn't match the release's SHA256SUMS, so Hersir builds 9.9.9 from source")).await;
    assert!(log_of(&update::status(&s.st)).contains(&format!("but the release's SHA256SUMS says {}", "0".repeat(64))));
}

#[tokio::test]
async fn with_a_good_signature_and_no_build_for_this_system_it_builds_from_source_and_says_why() {
    let Some((s, lib, archive)) = ready_scratch() else { return };
    s.list(&[SUMS, SIG]);
    builds_from_source(&s, &lib, &format!("The release has no ready-made build for this system ({archive}), so Hersir builds 9.9.9 from source")).await;
}

#[tokio::test]
async fn a_download_that_fails_builds_from_source_and_says_why() {
    let Some((s, lib, archive)) = ready_scratch() else { return };
    std::fs::remove_file(s.t.join("release").join(&archive)).unwrap();
    update::check(&s.st).await;
    update::start(&s.st, "9.9.9").unwrap();
    let job = wait_for_update(&s.st).job.unwrap();
    assert_eq!(job.step, "installed", "{job:?}");
    let why = job.from_source.unwrap();
    assert!(why.starts_with(&format!("Couldn't download {archive}: ")) && why.ends_with(", so Hersir builds 9.9.9 from source"), "{why}");
    assert!(s.t.join("marks/build").exists());
    assert_eq!(says(&lib.join("hersir")), "hersir 9.9.9");
}

/// A local HTTP server that sends the start of a 100 MB file, then nothing more for a minute: a download in progress.
fn slow_server() -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://127.0.0.1:{}/hersir.tar.gz", listener.local_addr().unwrap().port());
    std::thread::spawn(move || {
        use std::io::Read;
        let Ok((mut conn, _)) = listener.accept() else { return };
        let _ = conn.read(&mut [0u8; 4096]);
        let _ = conn.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 104857600\r\n\r\n");
        let _ = conn.write_all(&[0u8; 65536]);
        std::thread::sleep(Duration::from_secs(60));
    });
    url
}

/// Starts the update of `s` (a ready scratch) with its ready-made build `archive` on a slow server, and returns once
/// the download has begun.
async fn at_the_download(s: &Scratch, archive: &str) {
    let latest = std::fs::read_to_string(s.t.join("latest.json")).unwrap();
    let file = format!("file://{}", s.t.join("release").join(archive).display());
    std::fs::write(s.t.join("latest.json"), latest.replace(&file, &slow_server())).unwrap();
    update::check(&s.st).await;
    update::start(&s.st, "9.9.9").unwrap();
    assert!(wait_for_step(&s.st, "download"), "the update shows its download step: {:?}", update::status(&s.st).job);
    let part = s.t.join("data/update").join(archive);
    let until = Instant::now() + Duration::from_secs(30);
    while std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0) == 0 {
        assert!(Instant::now() < until, "the download never began");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The update ended at its download: stopped, nothing built, backed up or installed, no part of the download left.
fn stopped_at_the_download(s: &Scratch, lib: &Path, archive: &str, asked: Instant) {
    let done = wait_for_update(&s.st);
    assert!(asked.elapsed() < Duration::from_secs(15), "it stopped soon: {:?}", asked.elapsed());
    let job = done.job.clone().unwrap();
    assert_eq!(job.step, "stopped", "{job:?}\n{}", log_of(&done));
    assert_eq!((job.problem.as_deref(), job.from_source.as_deref()), (None, None), "a stop isn't a failure, and doesn't build instead");
    assert!(job.unchanged);
    assert!(!s.t.join("marks/build").exists() && !s.t.join("marks/install").exists() && s.backups().is_empty());
    assert_eq!(says(&lib.join("hersir")), format!("hersir {VERSION}"));
    assert!(!s.t.join("data/update").join(archive).exists(), "the part it downloaded is gone");
    assert!(log_of(&done).contains("== Stopped"));
    assert_eq!(done.available.map(|r| r.version).as_deref(), Some("9.9.9"), "it can be started again");
}

#[tokio::test]
async fn stop_during_the_download_ends_the_update_and_the_installed_hersir_stays() {
    let Some((s, lib, archive)) = ready_scratch() else { return };
    at_the_download(&s, &archive).await;
    let asked = Instant::now();
    let st = update::stop(&s.st);
    assert!(st.job.is_some());
    stopped_at_the_download(&s, &lib, &archive, asked);
}

#[tokio::test]
async fn quitting_hersir_during_the_download_ends_the_update() {
    let Some((s, lib, archive)) = ready_scratch() else { return };
    at_the_download(&s, &archive).await;
    let asked = Instant::now();
    update::on_exit(&s.st);
    stopped_at_the_download(&s, &lib, &archive, asked);
}

#[tokio::test]
async fn a_release_a_check_from_before_ga_253_found_is_checked_again_at_once() {
    let s = scratch("9.9.9");
    let now = gizai_core::ids::now_ms();
    let mut old = gizai_agents::update::parse_release(r#"{"tag_name": "v9.9.9"}"#).unwrap();
    old.assets = None;
    settings::set(&s.st.db, "update_last_check", &LastCheck { at: now, latest: Some(old.clone()), problem: None }).unwrap();
    let st = update::status(&s.st);
    assert_eq!((st.available, st.unsigned.map(|r| r.version)), (None, Some("9.9.9".into())), "not known to be signed: not offered");
    assert!(update::tick(&s.st, now).await, "a check from before GA-253 kept no files: checked again at once");
    assert_eq!(update::status(&s.st).available.map(|r| r.version).as_deref(), Some("9.9.9"), "signed, so offered now");
    assert!(!update::tick(&s.st, gizai_core::ids::now_ms()).await, "and not again until it is due");
}

// ---------- GA-199: a Hersir from a package never updates itself, and says how to update it ----------

const AUR_TEXT: &str = "Hersir came from the AUR, so it doesn't update itself. Update it with yay -Syu, then restart Hersir.";
const HOMEBREW_TEXT: &str = "Hersir came from Homebrew, so it doesn't update itself. Update it with brew update && brew upgrade hersir, then restart Hersir.";
const SCOOP_TEXT: &str = "Hersir came from Scoop, so it doesn't update itself. Update it with scoop update; scoop update hersir, then restart Hersir.";
const PACKAGE_TEXT: &str = "Hersir came from a package, so it doesn't update itself. Update it with the package manager that installed it, then restart Hersir.";

/// Hersir (this version) in <prefix>/lib/hersir, where install.sh would put it too (as the AUR's /usr/lib/hersir/hersir
/// is), with the release v9.9.9 signed (and this system's ready-made build, where there is one). Then
/// hersir-package.txt saying `mark` beside it, read as the app reads it when it starts (set_exe).
fn package_scratch(mark: &str) -> (Scratch, PathBuf) {
    let (s, lib) = match ready_scratch() {
        Some((s, lib, _)) => (s, lib),
        None => hersir_scratch("lib/hersir"),
    };
    let without = update::status(&s.st);
    assert_eq!(without.install_to.as_deref(), Some(s.prefix.display().to_string().as_str()), "without a mark it would update itself");
    assert_eq!((without.package, without.update_command), (None, None));
    std::fs::write(lib.join("hersir-package.txt"), format!("{mark}\n")).unwrap();
    s.st.updates.set_exe(Some(lib.join("hersir")));
    (s, lib)
}

/// A package's Hersir: its status has `package`, `command`, no installTo and `text` in cannotInstall, word for word; the
/// check still offers the newer signed release; start_update fails with `text`, before a check and after it, and nothing
/// was fetched, downloaded, built, backed up or installed.
async fn never_updates_itself(s: &Scratch, lib: &Path, package: &str, command: Option<&str>, text: &str) {
    let before = update::status(&s.st);
    assert_eq!(before.package.as_deref(), Some(package), "{before:?}");
    assert_eq!(before.update_command.as_deref(), command);
    assert_eq!((before.install_to.as_deref(), before.cannot_install.as_deref()), (None, Some(text)));
    assert_eq!(update::start(&s.st, "9.9.9").unwrap_err(), text, "before a check");

    let st = update::check(&s.st).await;
    assert_eq!(st.problem, None, "the check still runs");
    let offered = st.available.clone().expect("the newer signed release still shows");
    assert_eq!((offered.version.as_str(), offered.signed()), ("9.9.9", true));
    assert_eq!(st.unsigned, None);
    assert_eq!((st.package.as_deref(), st.update_command.as_deref()), (Some(package), command));
    assert_eq!((st.install_to.as_deref(), st.cannot_install.as_deref()), (None, Some(text)));
    assert_eq!(st.installed, None);

    let program = std::fs::read(lib.join("hersir")).unwrap();
    assert_eq!(update::start(&s.st, "9.9.9").unwrap_err(), text, "after the check");
    let after = update::status(&s.st);
    assert!(after.job.is_none(), "no update started: {:?}", after.job);
    assert!(!s.t.join("data/update").exists(), "nothing was fetched, downloaded or built");
    assert!(!s.t.join("marks/build").exists() && !s.t.join("marks/install").exists(), "install.sh never ran");
    assert!(s.backups().is_empty(), "no backup");
    assert_eq!(std::fs::read(lib.join("hersir")).unwrap(), program, "the package's Hersir is as it was");
    assert!(update::restart_command(&s.st).is_err(), "nothing to restart into");
}

#[tokio::test]
async fn a_hersir_from_the_aur_never_updates_itself_and_says_how_to_update_it() {
    let (s, lib) = package_scratch("aur");
    never_updates_itself(&s, &lib, "aur", Some("yay -Syu"), AUR_TEXT).await;
    // a restart after a restore starts the same program again, not an install in its prefix
    let again = update::start_again_command(&s.st).unwrap();
    let args: Vec<String> = again.get_args().map(|a| a.to_string_lossy().to_string()).collect();
    assert_eq!(args.last().map(String::as_str), Some(lib.join("hersir").display().to_string().as_str()), "{args:?}");
}

#[tokio::test]
async fn a_hersir_from_scoop_never_updates_itself_also_beside_install_ps1s_marker() {
    let (s, lib) = package_scratch("scoop");
    std::fs::write(lib.join("hersir-installed.txt"), "").unwrap();
    never_updates_itself(&s, &lib, "scoop", Some("scoop update; scoop update hersir"), SCOOP_TEXT).await;
}

#[tokio::test]
async fn a_hersir_from_homebrew_never_updates_itself() {
    let (s, lib) = package_scratch("homebrew");
    never_updates_itself(&s, &lib, "homebrew", Some("brew update && brew upgrade hersir"), HOMEBREW_TEXT).await;
}

#[tokio::test]
async fn a_hersir_from_another_package_says_the_general_text_and_no_command() {
    let (s, lib) = package_scratch("  Nix ");
    never_updates_itself(&s, &lib, "nix", None, PACKAGE_TEXT).await;
}

#[tokio::test]
async fn a_package_s_unsigned_release_shows_as_unsigned_and_start_says_the_package_s_text() {
    let (s, _lib) = package_scratch("aur");
    s.list(&[SUMS]);
    let st = update::check(&s.st).await;
    assert_eq!(st.available, None, "not signed: not offered");
    assert_eq!(st.unsigned.as_ref().map(|r| r.tag.as_str()), Some("v9.9.9"), "it says it is out, not signed yet");
    assert_eq!(update::start(&s.st, "9.9.9").unwrap_err(), AUR_TEXT, "the package's text, whichever release");
    assert!(!s.t.join("data/update").exists(), "nothing was fetched");
    s.list(&[SUMS, SIG]);
    let st = update::check(&s.st).await;
    assert_eq!((st.available.map(|r| r.version), st.unsigned), (Some("9.9.9".into()), None), "once signed it is announced");
}

#[tokio::test]
async fn an_empty_mark_is_no_package_and_the_update_works_as_before() {
    let (s, lib) = package_scratch("");
    let st = update::check(&s.st).await;
    assert_eq!((st.package.clone(), st.update_command.clone(), st.cannot_install.clone()), (None, None, None), "{st:?}");
    assert_eq!(st.install_to.as_deref(), Some(s.prefix.display().to_string().as_str()));
    update::start(&s.st, "9.9.9").unwrap();
    let done = wait_for_update(&s.st);
    assert_eq!(done.job.clone().unwrap().step, "installed", "{:?}", done.job);
    assert_eq!(says(&lib.join("hersir")), "hersir 9.9.9");
}

#[tokio::test]
async fn the_mark_is_read_again_with_the_program_and_set_package_overrides_it() {
    let (s, lib) = package_scratch("aur");
    assert_eq!(update::status(&s.st).package.as_deref(), Some("aur"));
    std::fs::remove_file(lib.join("hersir-package.txt")).unwrap();
    s.st.updates.set_exe(Some(lib.join("hersir")));
    let st = update::status(&s.st);
    assert_eq!((st.package, st.cannot_install), (None, None), "the mark is gone");
    s.st.updates.set_package(Some("scoop"));
    let st = update::status(&s.st);
    assert_eq!((st.package.as_deref(), st.cannot_install.as_deref(), st.install_to), (Some("scoop"), Some(SCOOP_TEXT), None));
    s.st.updates.set_package(None);
    assert_eq!(update::status(&s.st).install_to.as_deref(), Some(s.prefix.display().to_string().as_str()));
}

// macOS: a Homebrew formula's Hersir runs from …/Cellar/hersir/<version>, where install.sh's layout would have it update
// itself into the Cellar; a link into it (Homebrew's bin/hersir) counts too. No mark needed there.
#[cfg(target_os = "macos")]
#[tokio::test]
async fn on_macos_a_hersir_in_homebrews_cellar_never_updates_itself_without_a_mark() {
    let (s, _lib) = hersir_scratch("lib/hersir");
    let cellar = s.t.join("homebrew/Cellar/hersir/9.0.0/lib/hersir");
    write_script(&cellar.join("hersir"), &format!("#!/bin/sh\n[ \"$1\" = --version ] && echo 'hersir {VERSION}'\nexit 0\n"));
    std::fs::create_dir_all(s.t.join("homebrew/bin")).unwrap();
    std::os::unix::fs::symlink("../Cellar/hersir/9.0.0/lib/hersir/hersir", s.t.join("homebrew/bin/hersir")).unwrap();
    for exe in [cellar.join("hersir"), s.t.join("homebrew/bin/hersir")] {
        s.st.updates.set_exe(Some(exe.clone()));
        let st = update::check(&s.st).await;
        assert_eq!((st.package.as_deref(), st.update_command.as_deref()), (Some("homebrew"), Some("brew update && brew upgrade hersir")), "{exe:?}");
        assert_eq!((st.install_to.as_deref(), st.cannot_install.as_deref()), (None, Some(HOMEBREW_TEXT)), "{exe:?}");
        assert_eq!(st.available.map(|r| r.version).as_deref(), Some("9.9.9"));
        assert_eq!(update::start(&s.st, "9.9.9").unwrap_err(), HOMEBREW_TEXT);
        assert!(!s.t.join("data/update").exists(), "nothing was fetched");
    }
}
