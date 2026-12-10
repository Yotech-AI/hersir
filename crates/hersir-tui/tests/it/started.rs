//! The program `hersir-tui` without `--demo`, against the fake Hersir: what stops it, with which sentence and exit code 1
//! (a Hersir that serves only newer hersir-tui, one without the client API, no key, a key Hersir refuses, the lock held
//! without a socket), and starting Hersir when it doesn't run: `hersir --background`, on the data folder it waits for, in
//! a session of its own, never a second one. On Linux, in a pseudo-terminal: the board from Hersir, "Reconnecting…" when
//! Hersir quits, back when it starts again, never starting Hersir by itself, and q leaving Hersir running.
//!
//! Each run is hersir-tui copied into a folder of its own (`Program`), so the Hersir it would start is the one beside it:
//! on Linux and macOS a fake `hersir` script that writes what it got to a file; on Windows none. Never target/debug/hersir.
use crate::fake::{self, FakeHersir, Folder, Hello, KEY, NOT_THE_KEY};
#[cfg(unix)]
use serde_json::json;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

const BIN: &str = env!("CARGO_BIN_EXE_hersir-tui");
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// hersir-tui in a folder of its own, beside a fake `hersir` (Linux and macOS).
struct Program {
    /// Removed with the test.
    _folder: Folder,
    exe: PathBuf,
    /// What the fake `hersir` got, once it ran.
    started: PathBuf,
}

impl Program {
    fn new() -> Program {
        let folder = Folder::new("bin");
        let exe = folder.0.join(if cfg!(windows) { "hersir-tui.exe" } else { "hersir-tui" });
        std::fs::copy(BIN, &exe).unwrap();
        let started = folder.0.join("started");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            // `hersir --version` says an older Hersir's version; `hersir --background` makes the data folder as Hersir
            // does, writes what it got, and ends with FAKE_EXIT (Hersir's own --background ends once it runs)
            let script = format!(
                r#"#!/bin/sh
if [ "$1" = "--version" ]; then echo "hersir 0.21.0"; exit 0; fi
mkdir -p "$HERSIR_DATA_DIR"
{{
  echo "args=$*"
  echo "data=$HERSIR_DATA_DIR"
  echo "pwd=$(pwd)"
  echo "pid=$$"
  echo "pgid=$(ps -o pgid= -p $$ | tr -d ' ')"
  echo "tmux=${{TMUX:-}}"
}} > "{m}.tmp"
mv "{m}.tmp" "{m}"
exit ${{FAKE_EXIT:-0}}
"#,
                m = started.display()
            );
            let hersir = folder.0.join("hersir");
            std::fs::write(&hersir, script).unwrap();
            std::fs::set_permissions(&hersir, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        // run each once: a copy just written may still be open in a process another test thread forks (until its exec)
        settle(&exe);
        #[cfg(unix)]
        settle(&folder.0.join("hersir"));
        Program { _folder: folder, exe, started }
    }

    /// The program on the data folder `data_dir`, the test's keychain file, with no terminal (on Linux and macOS a
    /// session of its own, so it can't reach the terminal the tests run in).
    fn command(&self, data_dir: &Path) -> Command {
        let keychain = fake::keychain(data_dir, None);
        self.command_with(data_dir, &keychain)
    }

    fn command_with(&self, data_dir: &Path, keychain: &Path) -> Command {
        let mut cmd = Command::new(&self.exe);
        cmd.env("HERSIR_DATA_DIR", data_dir)
            .env("HERSIR_FAKE_KEYCHAIN", keychain)
            .env_remove("GIZAI_DATA_DIR")
            .env_remove("HERSIR_TUI_TEST_PANIC")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // Windows: no fake `hersir` beside it, and none from PATH either (CI's Windows runner has a hersir.exe on it), so
        // hersir-tui finds no Hersir to ask its version or to start
        #[cfg(windows)]
        {
            if let Some(path) = std::env::var_os("PATH") {
                let dirs = std::env::split_paths(&path).filter(|d| !d.join("hersir.exe").is_file());
                cmd.env("PATH", std::env::join_paths(dirs).unwrap());
            }
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            // SAFETY: setsid is async-signal-safe.
            unsafe {
                cmd.pre_exec(|| {
                    libc::setsid();
                    Ok(())
                });
            }
        }
        cmd
    }

    /// Whether the fake `hersir` ran, and what it got.
    fn started(&self) -> Option<String> {
        std::fs::read_to_string(&self.started).ok()
    }
}

/// Starts `cmd`, again while the system says its program is busy (ETXTBSY: a program just written is still open for
/// writing in a process another test thread forked, until that one execs).
fn spawn(cmd: &mut Command) -> Child {
    let mut tries = 0;
    loop {
        match cmd.spawn() {
            Ok(child) => return child,
            Err(e) if cfg!(unix) && e.raw_os_error() == Some(26) && tries < 100 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => panic!("{cmd:?} doesn't start: {e}"),
        }
    }
}

/// Runs a program just written once (`--version`), so that it is no longer busy for the test.
fn settle(program: &Path) {
    let child = spawn(Command::new(program).arg("--version").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()));
    finish(child, Duration::from_secs(30));
}

/// Waits for the program's end, at most `within`.
fn finish(mut child: Child, within: Duration) -> Output {
    let start = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed() > within {
            let _ = child.kill();
            panic!("hersir-tui didn't end within {within:?}: {:?}", child.wait_with_output().unwrap());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    child.wait_with_output().unwrap()
}

fn run(cmd: &mut Command) -> (i32, String, String) {
    let out = finish(spawn(cmd), Duration::from_secs(60));
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

/// Keeps the key of `fake`'s data folder in the keychain file, and the program's command for it.
fn command_for(p: &Program, fake: &FakeHersir) -> Command {
    let keychain = fake::keychain(&fake.dir, Some(KEY));
    p.command_with(&fake.dir, &keychain)
}

#[test]
fn a_hersir_that_serves_only_newer_hersir_tui_gets_its_sentence_and_exit_code_1() {
    let p = Program::new();
    let fake = FakeHersir::start();
    fake.set_hello(Hello::Welcome { version: "99.1.0".into(), min_client: "99.0.0".into() });
    let (code, out, err) = run(&mut command_for(&p, &fake));
    assert_eq!(code, 1, "{err}");
    assert!(out.is_empty(), "{out}");
    assert_eq!(err.trim(), format!("Update Hersir: hersir-tui {VERSION} is older than Hersir 99.1.0 serves."));
    // as Hersir refuses it itself
    fake.set_hello(Hello::Refuse("Update hersir-tui: Hersir 0.30.0 works with hersir-tui 0.30.0 and newer.".into()));
    let (code, _, err) = run(&mut command_for(&p, &fake));
    assert_eq!(code, 1, "{err}");
    assert_eq!(err.trim(), format!("Update Hersir: hersir-tui {VERSION} is older than Hersir 0.30.0 serves."));
    assert!(p.started().is_none(), "no Hersir started");
}

#[test]
fn a_hersir_without_the_client_api_gets_its_sentence_and_exit_code_1() {
    let p = Program::new();
    let fake = FakeHersir::start();
    fake.set_hello(Hello::Mcp);
    // the Hersir beside hersir-tui says its version (on Windows there is none)
    let want = if cfg!(unix) {
        "Hersir 0.21.0 has no terminal API yet: update Hersir."
    } else {
        "This Hersir has no terminal API yet: update Hersir."
    };
    let (code, _, err) = run(&mut command_for(&p, &fake));
    assert_eq!(code, 1, "{err}");
    assert_eq!(err.trim(), want);
    // an older Hersir never made a key: the same sentence, not "no key"
    let (code, _, err) = run(&mut p.command(&fake.dir));
    assert_eq!(code, 1, "{err}");
    assert_eq!(err.trim(), want);
    assert!(p.started().is_none(), "no Hersir started");
}

#[test]
fn no_key_or_a_key_hersir_refuses_says_so_and_exits_with_code_1() {
    let p = Program::new();
    let fake = FakeHersir::start();
    // no key in the keychain
    let (code, _, err) = run(&mut p.command(&fake.dir));
    assert_eq!(code, 1, "{err}");
    assert_eq!(err.trim(), "hersir-tui finds no terminal key. Start Hersir once: it makes the terminal key.");
    // a key Hersir replaced
    let keychain = fake::keychain(&fake.dir, Some("an older key"));
    let (code, _, err) = run(&mut p.command_with(&fake.dir, &keychain));
    assert_eq!(code, 1, "{err}");
    assert!(err.contains(NOT_THE_KEY), "{err}");
    assert!(!err.contains("panicked"), "{err}");
    assert!(p.started().is_none(), "no Hersir started");
}

/// GA-406 QA 2: a Hersir that runs already gets one hello: a key it refuses, or no key (then the one hello, with no key,
/// asks whether it has the client API), stops hersir-tui at once, with no waiting for a key.
#[test]
fn a_hersir_running_already_gets_one_hello_and_no_waiting() {
    let p = Program::new();
    let fake = FakeHersir::start();
    let keychain = fake::keychain(&fake.dir, Some("an older key"));
    let t = Instant::now();
    let (code, _, err) = run(&mut p.command_with(&fake.dir, &keychain));
    assert_eq!(code, 1, "{err}");
    assert_eq!(err.trim(), NOT_THE_KEY);
    assert!(t.elapsed() < Duration::from_secs(10), "it took {:?}", t.elapsed());
    assert_eq!(fake.hellos().len(), 1, "{:?}", fake.hellos());
    let t = Instant::now();
    let (code, _, err) = run(&mut p.command(&fake.dir));
    assert_eq!(code, 1, "{err}");
    assert_eq!(err.trim(), "hersir-tui finds no terminal key. Start Hersir once: it makes the terminal key.");
    assert!(t.elapsed() < Duration::from_secs(10), "it took {:?}", t.elapsed());
    let hellos = fake.hellos();
    assert_eq!(hellos.len(), 2, "{hellos:?}");
    assert_eq!(hellos[1]["token"], "");
    assert!(p.started().is_none(), "no Hersir started");
}

/// Linux: a keychain that can't be reached (no session bus, so no Secret Service) says what to do; a release build reads
/// the keychain, as a debug one does without HERSIR_FAKE_KEYCHAIN.
#[cfg(target_os = "linux")]
#[test]
fn no_keychain_says_what_to_start() {
    let p = Program::new();
    let data = Folder::new("nokeychain");
    // a session bus that isn't there, and none at all (nothing to start one with: no display, no runtime folder)
    let gone: &[(&str, Option<&str>)] = &[("DBUS_SESSION_BUS_ADDRESS", Some("unix:path=/nonexistent/bus"))];
    let none: &[(&str, Option<&str>)] =
        &[("DBUS_SESSION_BUS_ADDRESS", None), ("XDG_RUNTIME_DIR", None), ("DISPLAY", None), ("WAYLAND_DISPLAY", None)];
    for vars in [gone, none] {
        let mut cmd = p.command(&data.0);
        cmd.env_remove("HERSIR_FAKE_KEYCHAIN").env_remove("GIZAI_FAKE_KEYCHAIN");
        for (k, v) in vars {
            match v {
                Some(v) => cmd.env(k, v),
                None => cmd.env_remove(k),
            };
        }
        let (code, _, err) = run(&mut cmd);
        assert_eq!(code, 1, "{err}");
        assert!(err.starts_with("hersir-tui") && err.contains("keychain"), "{err}");
        assert!(!err.contains("panicked"), "{err}");
        assert!(p.started().is_none(), "no Hersir started without a key to reach it");
        eprintln!("no keychain ({vars:?}): {}", err.trim());
    }
}

/// A private session bus, with no services (so no Secret Service): killed when the test ends.
#[cfg(target_os = "linux")]
struct Bus {
    daemon: Child,
    address: String,
    _folder: Folder,
}

#[cfg(target_os = "linux")]
impl Bus {
    fn start() -> Option<Bus> {
        use std::io::{BufRead, BufReader};
        let folder = Folder::new("bus");
        let config = folder.0.join("bus.conf");
        let socket = folder.0.join("bus");
        std::fs::write(
            &config,
            format!(
                r#"<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>session</type>
  <listen>unix:path={}</listen>
  <auth>EXTERNAL</auth>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
"#,
                socket.display()
            ),
        )
        .unwrap();
        let mut daemon = Command::new("dbus-daemon")
            .arg(format!("--config-file={}", config.display()))
            .args(["--nofork", "--print-address=1"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut address = String::new();
        BufReader::new(daemon.stdout.take().unwrap()).read_line(&mut address).ok()?;
        let address = address.trim().to_string();
        if address.is_empty() {
            let _ = daemon.kill();
            let _ = daemon.wait();
            return None;
        }
        Some(Bus { daemon, address, _folder: folder })
    }
}

#[cfg(target_os = "linux")]
impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

/// Linux: a session bus with no Secret Service on it (no gnome-keyring, no KeePassXC): the sentence that says to start
/// one, and exit code 1.
#[cfg(target_os = "linux")]
#[test]
fn no_secret_service_says_to_start_one() {
    let Some(bus) = Bus::start() else {
        eprintln!("no dbus-daemon here: the no-Secret-Service test is skipped");
        return;
    };
    let p = Program::new();
    let data = Folder::new("nosecrets");
    let mut cmd = p.command(&data.0);
    cmd.env_remove("HERSIR_FAKE_KEYCHAIN").env_remove("GIZAI_FAKE_KEYCHAIN").env("DBUS_SESSION_BUS_ADDRESS", &bus.address);
    let (code, _, err) = run(&mut cmd);
    assert_eq!(code, 1, "{err}");
    assert_eq!(
        err.trim(),
        "hersir-tui reads the terminal key from the keychain, and no keychain is running: start a Secret Service, such as \
         gnome-keyring or KeePassXC, then try again."
    );
    assert!(p.started().is_none(), "no Hersir started without a key to reach it");
    drop(bus);
}

/// The data folder's lock is held (a Hersir runs or starts) but nothing answers on its socket: hersir-tui waits a moment,
/// says so and stops, and never starts a second Hersir.
#[cfg(unix)]
#[test]
fn the_lock_held_without_a_socket_says_so_and_never_starts_a_second_hersir() {
    let p = Program::new();
    let data = Folder::new("locked");
    let lock = std::fs::File::create(data.0.join("gizai.lock")).unwrap();
    lock.lock().unwrap();
    let t = Instant::now();
    let (code, _, err) = run(&mut p.command(&data.0));
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("Waiting for Hersir…"), "{err}");
    assert!(
        err.contains(&format!("Hersir is running with the data in {}, but it doesn't answer on its socket. Quit Hersir and open it again.", data.0.display())),
        "{err}"
    );
    assert!(!err.contains("Starting Hersir"), "{err}");
    assert!(p.started().is_none(), "a second Hersir was started: {:?}", p.started());
    assert!(t.elapsed() >= hersir_tui::hersir::LOCKED_WAIT, "it waited {:?}", t.elapsed());
    drop(lock);
}

/// Hersir doesn't run: hersir-tui says "Starting Hersir…", runs `hersir --background` beside it, on the absolute data
/// folder it waits for (which Hersir makes), in a session of its own, in the home folder, without the terminal's tmux;
/// reads the key Hersir made at its first start; and connects once Hersir's socket answers.
#[cfg(unix)]
#[test]
fn hersir_not_running_is_started_in_the_background_and_reached() {
    let p = Program::new();
    let parent = Folder::new("start");
    let data = parent.0.join("data");
    // the data folder named relative to where hersir-tui runs; Hersir makes it
    let mut cmd = p.command(&data);
    cmd.env("HERSIR_DATA_DIR", "data").current_dir(&parent.0).env("TMUX", "/tmp/tmux-1000/default,1,0").env("TMUX_PANE", "%1");
    let child = spawn(&mut cmd);
    assert!(fake::wait_until(Duration::from_secs(10), || p.started().is_some()), "hersir --background didn't run");
    let started = p.started().unwrap();
    let field = |name: &str| started.lines().find_map(|l| l.strip_prefix(&format!("{name}="))).unwrap_or_default().to_string();
    assert_eq!(field("args"), "--background");
    // absolute (macOS's temp folder is behind a symlink, which the working folder resolves)
    assert!(Path::new(&field("data")).is_absolute(), "{started}");
    assert_eq!(Path::new(&field("data")).canonicalize().unwrap(), data.canonicalize().unwrap(), "the data folder it waits for");
    let home = std::env::home_dir().filter(|h| h.is_dir()).unwrap();
    assert_eq!(PathBuf::from(field("pwd")).canonicalize().unwrap(), home.canonicalize().unwrap(), "started in the home folder");
    assert_eq!(field("pgid"), field("pid"), "a session of its own: closing the terminal doesn't stop it");
    assert_eq!(field("tmux"), "", "the terminal's tmux stays behind");
    // Hersir runs: it made its key and listens
    assert!(data.is_dir());
    fake::keychain(&data, Some(KEY));
    let mut fake = FakeHersir::at(&data);
    fake.listen();
    let out = finish(child, Duration::from_secs(40));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.starts_with("Starting Hersir…"), "{err}");
    assert_eq!(fake.hellos().len(), 1, "{err}");
    assert_eq!(fake.hellos()[0]["token"], KEY);
    assert_eq!(fake.watches().len(), 1, "{err}");
    // with no terminal it can't draw: that is all that stops it here
    assert!(err.contains("hersir-tui can't draw in this terminal"), "{err}");
    fake.quit();
}

/// Hersir's first start: its socket may answer before it has made the terminal key (crates/hersir-engine/src/start.rs makes the key
/// on a task of its own while the socket starts, and terminal_client::ensure writes the keychain before the database).
/// hersir-tui, which just started it, waits for the key within the start's 30 seconds, rather than saying "Start Hersir
/// once".
#[cfg(unix)]
#[test]
fn hersir_started_for_the_first_time_is_reached_once_it_made_its_key() {
    let p = Program::new();
    let parent = Folder::new("first");
    let data = parent.0.join("data");
    let child = spawn(&mut p.command(&data));
    assert!(fake::wait_until(Duration::from_secs(10), || p.started().is_some()), "hersir --background didn't run");
    // the socket answers first, the key comes a moment later
    let mut fake = FakeHersir::at(&data);
    fake.listen();
    std::thread::sleep(Duration::from_millis(500));
    fake::keychain(&data, Some(KEY));
    let out = finish(child, Duration::from_secs(40));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.starts_with("Starting Hersir…"), "{err}");
    assert!(!err.contains("finds no terminal key"), "hersir-tui started Hersir, then said to start it once:\n{err}");
    assert_eq!(fake.hellos().last().map(|h| h["token"].clone()), Some(json!(KEY)), "{err}");
    assert!(err.contains("hersir-tui can't draw in this terminal"), "{err}");
    fake.quit();
}

/// hersir-tui on the data folder `data` (with `keychain`) starts Hersir (the fake `hersir` beside it); once that ran, the
/// fake Hersir listens on `data` and answers hellos as `hello` says. hersir-tui's output, and how long it took after the
/// socket answered.
#[cfg(unix)]
fn started_then_listening(p: &Program, data: &Path, keychain: &Path, hello: Hello) -> (FakeHersir, Output, Duration) {
    let child = spawn(&mut p.command_with(data, keychain));
    assert!(fake::wait_until(Duration::from_secs(10), || p.started().is_some()), "hersir --background didn't run");
    let mut fake = FakeHersir::at(data);
    fake.set_hello(hello);
    fake.listen();
    let t = Instant::now();
    let out = finish(child, Duration::from_secs(60));
    (fake, out, t.elapsed())
}

#[cfg(unix)]
fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// GA-406 QA 2: a Hersir that starts while the keychain still holds a key it no longer knows makes a new one
/// (terminal_client::ensure): hersir-tui, which started it, reads the key again and says hello again until Hersir
/// accepts it, rather than stopping on the old key's refusal.
#[cfg(unix)]
#[test]
fn a_started_hersir_that_replaces_an_old_key_is_reached_with_its_new_one() {
    let p = Program::new();
    let data = Folder::new("newkey");
    let keychain = fake::keychain(&data.0, Some("an older key"));
    let child = spawn(&mut p.command_with(&data.0, &keychain));
    assert!(fake::wait_until(Duration::from_secs(10), || p.started().is_some()), "hersir --background didn't run");
    let mut fake = FakeHersir::at(&data.0);
    fake.listen();
    // the old key is refused, and hersir-tui tries again
    assert!(fake::wait_until(Duration::from_secs(10), || fake.hellos().len() >= 2), "no second hello: {:?}", fake.hellos());
    fake::keychain(&data.0, Some(KEY));
    let out = finish(child, Duration::from_secs(40));
    let err = stderr(&out);
    assert!(err.starts_with("Starting Hersir…"), "{err}");
    assert!(!err.contains(NOT_THE_KEY), "it stopped on the old key:\n{err}");
    let hellos = fake.hellos();
    assert_eq!(hellos[0]["token"], "an older key");
    assert_eq!(hellos.last().unwrap()["token"], KEY, "{hellos:?}");
    // one connection that Hersir accepted, watching once
    assert_eq!(fake.watches().len(), 1, "{err}");
    assert!(err.contains("hersir-tui can't draw in this terminal"), "{err}");
    fake.quit();
}

/// GA-406 QA 2: a Hersir that hersir-tui started but whose key never comes: after the start's 30 seconds (counted from
/// the start), the no-key sentence and exit code 1. Meanwhile it asked once, with no key, whether this Hersir has the
/// client API, and said no other hello.
#[cfg(unix)]
#[test]
fn a_started_hersir_whose_key_never_comes_says_so_after_the_start_wait() {
    let p = Program::new();
    let parent = Folder::new("nokeyever");
    let data = parent.0.join("data");
    let keychain = fake::keychain(&data, None);
    let t = Instant::now();
    let (mut fake, out, _) = started_then_listening(&p, &data, &keychain, Hello::welcome());
    let waited = t.elapsed();
    let err = stderr(&out);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(err.starts_with("Starting Hersir…"), "{err}");
    assert_eq!(err.lines().last(), Some("hersir-tui finds no terminal key. Start Hersir once: it makes the terminal key."), "{err}");
    let start_wait = hersir_tui::hersir::START_WAIT;
    assert!(waited >= start_wait - Duration::from_secs(1), "it gave up after {waited:?}");
    assert!(waited < start_wait + Duration::from_secs(10), "it waited {waited:?}");
    let hellos = fake.hellos();
    assert_eq!(hellos.len(), 1, "{hellos:?}");
    assert_eq!(hellos[0]["token"], "");
    assert_eq!(hellos[0]["protocol"], "hersir-client/1");
    fake.quit();
}

/// GA-406 QA 2: a Hersir that hersir-tui started and that turns out to be one from before the client API, or one that
/// serves only newer hersir-tui, gets its sentence at once (not after the start's 30 seconds), with exit code 1.
#[cfg(unix)]
#[test]
fn a_started_hersir_without_the_client_api_or_too_new_is_told_at_once() {
    let p = Program::new();
    // an older Hersir never makes a key
    let parent = Folder::new("startedold");
    let data = parent.0.join("data");
    let keychain = fake::keychain(&data, None);
    let (mut fake, out, took) = started_then_listening(&p, &data, &keychain, Hello::Mcp);
    let err = stderr(&out);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(err.starts_with("Starting Hersir…"), "{err}");
    assert_eq!(err.lines().last(), Some("Hersir 0.21.0 has no terminal API yet: update Hersir."), "{err}");
    assert!(took < Duration::from_secs(10), "it took {took:?}");
    assert_eq!(fake.hellos().len(), 1);
    fake.quit();
    // one that has a key, and serves only hersir-tui 99 and newer (started again: the fake `hersir` writes anew)
    std::fs::remove_file(&p.started).unwrap();
    let data = Folder::new("startednewer");
    let keychain = fake::keychain(&data.0, Some(KEY));
    let newer = Hello::Welcome { version: "99.1.0".into(), min_client: "99.0.0".into() };
    let (mut fake, out, took) = started_then_listening(&p, &data.0, &keychain, newer);
    let err = stderr(&out);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(err.starts_with("Starting Hersir…"), "{err}");
    assert_eq!(err.lines().last(), Some(format!("Update Hersir: hersir-tui {VERSION} is older than Hersir 99.1.0 serves.").as_str()), "{err}");
    assert!(took < Duration::from_secs(10), "it took {took:?}");
    assert_eq!(fake.hellos().len(), 1);
    fake.quit();
}

/// GA-406 QA 2: a Hersir that holds its lock and is still starting: hersir-tui waits for its socket, then for its key
/// (within the same 30 seconds), and reaches it; it never starts a second Hersir.
#[cfg(unix)]
#[test]
fn a_starting_hersir_that_holds_the_lock_is_reached_once_it_made_its_key() {
    let p = Program::new();
    let data = Folder::new("starting");
    let lock = std::fs::File::create(data.0.join("gizai.lock")).unwrap();
    lock.lock().unwrap();
    let child = spawn(&mut p.command(&data.0));
    std::thread::sleep(Duration::from_secs(1));
    let mut fake = FakeHersir::at(&data.0);
    fake.listen();
    std::thread::sleep(Duration::from_millis(500));
    fake::keychain(&data.0, Some(KEY));
    let out = finish(child, Duration::from_secs(40));
    let err = stderr(&out);
    assert!(err.starts_with("Waiting for Hersir…"), "{err}");
    assert!(!err.contains("Starting Hersir"), "{err}");
    assert!(!err.contains("finds no terminal key"), "{err}");
    assert!(p.started().is_none(), "a second Hersir was started: {:?}", p.started());
    assert_eq!(fake.hellos().last().map(|h| h["token"].clone()), Some(json!(KEY)), "{err}");
    assert_eq!(fake.watches().len(), 1, "{err}");
    assert!(err.contains("hersir-tui can't draw in this terminal"), "{err}");
    fake.quit();
    drop(lock);
}

#[cfg(unix)]
#[test]
fn a_hersir_that_stops_as_it_starts_says_so() {
    let p = Program::new();
    let data = Folder::new("fails");
    let mut cmd = p.command(&data.0);
    cmd.env("FAKE_EXIT", "3");
    let (code, _, err) = run(&mut cmd);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("Starting Hersir…"), "{err}");
    assert!(err.contains("Hersir stopped as it started (exit code 3). Open Hersir to see why."), "{err}");
}

/// util-linux's `script` (a pseudo-terminal), on Linux.
#[cfg(target_os = "linux")]
fn script() -> Option<&'static str> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let out = Command::new("script").arg("--version").output().ok()?;
    String::from_utf8_lossy(&out.stdout).contains("util-linux").then_some("script")
}

/// In a terminal: the board from Hersir, "Reconnecting…" when Hersir quits, the board back once it starts again (and
/// hersir-tui never starts it by itself), and q closes hersir-tui only.
#[cfg(target_os = "linux")]
#[test]
fn in_a_terminal_it_reconnects_without_starting_hersir_and_q_leaves_hersir_running() {
    use std::io::{Read, Write};
    use std::sync::{Arc, Mutex};
    let Some(script) = script() else {
        eprintln!("no util-linux script here: the terminal test is skipped");
        return;
    };
    let p = Program::new();
    let mut fake = FakeHersir::start();
    let keychain = fake::keychain(&fake.dir, Some(KEY));
    let cmd = format!("stty cols 160 rows 30; '{}'; echo EXIT=$?", p.exe.display());
    let mut child = Command::new(script)
        .args(["-qefc", &cmd, "/dev/null"])
        .env("SHELL", "/bin/sh")
        .env("TERM", "xterm-256color")
        .env("HERSIR_DATA_DIR", &fake.dir)
        .env("HERSIR_FAKE_KEYCHAIN", &keychain)
        .env_remove("HERSIR_TUI_TEST_PANIC")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let out = Arc::new(Mutex::new(Vec::<u8>::new()));
    let mut stdout = child.stdout.take().unwrap();
    let reader = {
        let out = out.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n) = stdout.read(&mut buf) {
                if n == 0 {
                    break;
                }
                out.lock().unwrap().extend_from_slice(&buf[..n]);
            }
        })
    };
    let mut stdin = child.stdin.take().unwrap();
    let text = || String::from_utf8_lossy(&out.lock().unwrap()).into_owned();
    // what the screen printed after `from`; a terminal answers where its cursor is (ESC [ 6 n), as this one does
    let mut answered = 0;
    let mut wait = |what: &str, from: usize, done: &dyn Fn(&str) -> bool, stdin: &mut std::process::ChildStdin| {
        let start = Instant::now();
        loop {
            let all = text();
            let asked = all.matches("\x1b[6n").count();
            while answered < asked {
                stdin.write_all(b"\x1b[1;1R").unwrap();
                stdin.flush().unwrap();
                answered += 1;
            }
            if done(&all[from.min(all.len())..]) {
                return all.len();
            }
            assert!(start.elapsed() < Duration::from_secs(20), "waited 20 s for {what}: {all:?}");
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    let at = wait("the board", 0, &|s| s.contains("Backlog") && s.contains("fake-pc"), &mut stdin);
    fake.quit();
    let at = wait("Reconnecting…", at, &|s| s.contains("Reconnecting"), &mut stdin);
    // a while without Hersir: hersir-tui keeps trying, and starts none
    std::thread::sleep(Duration::from_secs(2));
    assert!(p.started().is_none(), "hersir-tui started Hersir by itself: {:?}", p.started());
    fake.answer("list_tasks", FakeHersir::tasks_with_moved("KADE-4", "01a1b19a-2be3-7530-93d0-5b42ffde2a7a", "in_progress"));
    fake.listen();
    // the status bar names Hersir again, and KADE-4 is drawn in its new column (only what changed is drawn again)
    wait("back", at, &|s| s.contains("Hersir on fake-pc") && s.contains("KADE-4"), &mut stdin);
    assert_eq!(fake.watches().len(), 2);
    std::thread::sleep(Duration::from_millis(200));
    stdin.write_all(b"q").unwrap();
    stdin.flush().unwrap();
    wait("the exit", 0, &|s| s.contains("EXIT="), &mut stdin);
    let start = Instant::now();
    while child.try_wait().unwrap().is_none() {
        assert!(start.elapsed() < Duration::from_secs(20), "script didn't end");
        std::thread::sleep(Duration::from_millis(50));
    }
    drop(stdin);
    reader.join().unwrap();
    let all = text();
    let exit = all[all.find("EXIT=").unwrap() + 5..].lines().next().unwrap_or_default().trim().to_string();
    assert_eq!(exit, "0", "{all:?}");
    // Hersir keeps running after q
    assert!(hersir_tui::client::answers(&fake.socket()));
    assert!(p.started().is_none());
}
