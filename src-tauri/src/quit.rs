//! Quitting cleanly (the window's page process is the app's to end first: `web_content`, `src-tauri`).
//!
//! Agents at work (runs and chat answers) are stopped before Gizai quits, however it is asked to: Quit Gizai
//! completely (the tray or Settings), a signal, logging out (SIGTERM) or shutting down. They are recorded as stopped
//! because Gizai quit, and none outlives Gizai. On Linux with the slice for agent runs, whatever is still in that slice
//! then ends too (GA-211, `end_slice`): a browser a run started detached, a run that was slow to end. Every terminal
//! ends then too (GA-133, `end_terminals`), by the same paths; closing the window keeps Gizai and its terminals running,
//! and nothing is restored at the next start. With On quit on, Quit Gizai completely (not a signal) backs up once the
//! agents have stopped, before Gizai exits (GA-216, `backups`).
//!
//! Windows: logging off and shutting down reach Gizai as WM_ENDSESSION, which Tauri's event loop (tao) turns into its
//! last event (`RunEvent::Exit`) before it ends the process: agents at work end at once there (`end_agents`, within the
//! seconds Windows gives) and are recorded as stopped because Gizai quit. Gizai asks to be among the first programs
//! Windows ends, so it gets there before its agents hear of the logoff. Agents never outlive Gizai on Windows anyway:
//! they run in Job Objects that end with it.
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::{App, AppState, backups, chat, runs, runtime};

/// How long quitting waits for the agents it stops (Stop escalates to SIGKILL after 10 s, so 12 s is enough).
const STOP_WAIT: Duration = Duration::from_secs(12);
/// How long Gizai, as it exits, waits for the agents it ended at once to be recorded.
const END_WAIT: Duration = Duration::from_secs(4);

/// Set by the first request to quit while agents are at work: a second request quits at once.
static STOPPING: AtomicBool = AtomicBool::new(false);
/// Set once those agents have been stopped (or the wait for them is over), just before Gizai asks to quit again itself.
static STOPPED: AtomicBool = AtomicBool::new(false);

/// A request to quit with `code`, once the window has nothing to save any more: true while Hersir stays for now. With
/// agents at work it stops them first, then asks `app` to quit again (`stop_agents_first`); then, for Quit Hersir
/// completely with On quit on, it backs up first, at most 5 minutes (`backups`). A second request quits at once.
pub fn waits(st: &AppState, app: &Arc<dyn App>, code: i32) -> bool {
    stop_agents_first(st, app) || backups::quit_first(st, app, code)
}

/// A request to quit (Quit Gizai completely, a signal, the app quitting itself). With agents at work, the first request
/// stops them and quits once they have ended (at most 12 s), so Gizai stays for now: returns true. A second request,
/// or one with no agents at work, quits at once. A second request quits at once without the quit's backup too (GA-216).
fn stop_agents_first(st: &AppState, app: &Arc<dyn App>) -> bool {
    let busy = !runs::live(st).is_empty() || !chat::live(st).is_empty() || chat::checking(st);
    if !busy {
        return false;
    }
    if STOPPING.swap(true, Ordering::SeqCst) {
        // Gizai's own request once the agents have stopped may still back up first; yours while they stop doesn't
        if !STOPPED.load(Ordering::SeqCst) {
            st.backups.quit_without_backup();
        }
        return false;
    }
    let (st, app) = (st.clone(), app.clone());
    runtime::spawn(async move {
        tokio::join!(runs::stop_all(&st, STOP_WAIT), chat::stop_all(&st, STOP_WAIT));
        STOPPED.store(true, Ordering::SeqCst);
        app.quit(0);
    });
    true
}

/// Gizai exits: agents still at work (asked to quit again while they were being stopped, or slow to stop) end at
/// once, SIGKILL to their process groups, and Gizai waits a moment (at most 4 s) until they are recorded as stopped
/// because Gizai quit. On the main thread, as Gizai's last step: the runs' own tasks record them meanwhile.
pub fn end_agents(st: &AppState) {
    if runs::kill_all(st) + chat::kill_all(st) == 0 {
        return;
    }
    let t0 = Instant::now();
    while (!runs::live(st).is_empty() || !chat::live(st).is_empty() || chat::checking(st)) && t0.elapsed() < END_WAIT {
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Gizai exits, once its agents have ended (`end_agents`): whatever still runs in its slice for agent runs ends too
/// (GA-211, `run_memory::end_leftovers`: SIGTERM, SIGKILL 3 s later), so nothing outlives Gizai. Linux with the slice;
/// Gizai itself and its terminals are outside it.
pub fn end_slice(st: &AppState) {
    crate::run_memory::end_leftovers(st);
}

/// Gizai exits: every terminal ends, with its shell and everything it started (`terminal::end_all`: SIGHUP, the
/// pseudo-terminal closed and SIGKILL after 3 s to what is left; on Windows its Job Object at once). On a thread of its
/// own, so it runs alongside `end_agents`: join it after that.
pub fn end_terminals(st: &AppState) -> std::thread::JoinHandle<()> {
    let st = st.clone();
    std::thread::spawn(move || crate::terminal::end_all(&st))
}

/// SIGTERM (`kill`, logging out, the headless test scripts), SIGINT (Ctrl+C) and SIGHUP (a closed terminal)
/// quit Gizai the way Quit Gizai completely does: agents at work are stopped first, and a second signal quits at
/// once. A signal that was ignored when Gizai started (nohup, a background job in a script) stays ignored.
#[cfg(unix)]
pub fn on_signals(st: &AppState, app: &Arc<dyn App>) {
    use tokio::signal::unix::{SignalKind, signal};
    // Registered now rather than in the tasks, so a signal right after setup quits this way too.
    let _in_runtime = runtime::handle().enter();
    for (sig, name) in [(libc::SIGTERM, "SIGTERM"), (libc::SIGINT, "SIGINT"), (libc::SIGHUP, "SIGHUP")] {
        if ignored(sig) {
            continue;
        }
        let Ok(mut signals) = signal(SignalKind::from_raw(sig)) else { continue };
        let (st, app) = (st.clone(), app.clone());
        runtime::spawn(async move {
            while signals.recv().await.is_some() {
                // At once, not after the event loop has heard: logging out and shutting down send SIGTERM to the
                // agents too, and a run or chat answer that ends now was stopped because Gizai quit (not failed).
                runs::mark_closing(&st);
                // only Quit Gizai completely backs up on quit (GA-216); a signal during that backup quits at once
                st.backups.quit_without_backup();
                // So a log of Gizai's output shows why it quit.
                eprintln!("hersir: quitting on {name}");
                app.quit(0);
            }
        });
    }
}

/// Windows, a Gizai with a console (a dev build, started from a terminal): Ctrl+C, Ctrl+Break and closing that console
/// quit Gizai the way Quit Gizai completely does, and a second one quits at once. A closed console gives Gizai only a
/// moment before Windows ends it: its agents end with it through their Job Objects. An installed Gizai has no console;
/// logging off and shutting down reach it as WM_ENDSESSION (see the top of this file). Gizai also asks Windows to end it
/// before the programs it started (shutdown level 0x300; programs start at 0x280), so its agents are still at work when
/// it records them as stopped because Gizai quit.
#[cfg(windows)]
pub fn on_signals(st: &AppState, app: &Arc<dyn App>) {
    use tokio::signal::windows::{ctrl_break, ctrl_c, ctrl_close};
    // SAFETY: a plain call with no pointers; failing only leaves the usual order.
    unsafe {
        windows_sys::Win32::System::Threading::SetProcessShutdownParameters(0x300, 0);
    }
    // Registered now rather than in the tasks, so an event right after setup quits this way too.
    let _in_runtime = runtime::handle().enter();
    let quit = |name: &'static str| {
        let (st, app) = (st.clone(), app.clone());
        move || {
            runs::mark_closing(&st);
            st.backups.quit_without_backup();
            eprintln!("hersir: quitting on {name}");
            app.quit(0);
        }
    };
    if let Ok(mut events) = ctrl_c() {
        let quit = quit("Ctrl+C");
        runtime::spawn(async move {
            while events.recv().await.is_some() {
                quit();
            }
        });
    }
    if let Ok(mut events) = ctrl_break() {
        let quit = quit("Ctrl+Break");
        runtime::spawn(async move {
            while events.recv().await.is_some() {
                quit();
            }
        });
    }
    if let Ok(mut events) = ctrl_close() {
        let quit = quit("a closed console");
        runtime::spawn(async move {
            while events.recv().await.is_some() {
                quit();
            }
        });
    }
}

/// Whether `sig` is set to be ignored (SIG_IGN).
#[cfg(unix)]
fn ignored(sig: libc::c_int) -> bool {
    // SAFETY: with no new action, sigaction only reads the current one into memory we own.
    unsafe {
        let mut old: libc::sigaction = std::mem::zeroed();
        libc::sigaction(sig, std::ptr::null(), &mut old) == 0 && old.sa_sigaction == libc::SIG_IGN
    }
}
