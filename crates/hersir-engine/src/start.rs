//! Hersir's start and end (GA-440): everything that works in the background, each thing once and in this order (`start`),
//! and how all of it ends (`end`). The program around the engine opens the data first (`open`), asks `quit::waits` before
//! it ends, and calls `end` when it does.
use std::sync::Arc;

use crate::runtime::{spawn, spawn_blocking};
use crate::{App, AppState, backups, board, cloud, code, housekeeping, logs, mcp, memory, notifications, pulls, quit, remote, run_memory, runs,
            terminal_client, update};

/// GA-404: `hersir --background` starts Hersir with its window hidden, as after closing it: its agents, board checks, chat,
/// Remote, the tray and the socket run, and opening Hersir later shows its window. When Hersir runs already it changes
/// nothing (`started_again`). The terminal app starts Hersir so when it isn't running.
pub const BACKGROUND: &str = "--background";

/// Whether a start's arguments ask for `--background`.
pub fn background_start<S: AsRef<str>>(args: &[S]) -> bool {
    args.iter().any(|a| a.as_ref() == BACKGROUND)
}

/// Starts the engine on its opened data, once, for the program `app`. What runs a device's and the terminal's calls is set
/// before (`Remote::set_handler`, `client::Clients::set_handler`): until then each call is refused.
///
/// `test_run`: a headless test or screenshot run (scripts/ui-test.sh, scripts/shot-cage.sh). It leaves what isn't the
/// test's alone: your Claude Code's memory, your keychain, GitHub, app.hersir.dev and Hersir Cloud.
pub fn start(st: &AppState, app: &Arc<dyn App>, test_run: bool) {
    // Memory for agent runs (GA-202): from now on agent processes start in this Gizai's own slice on Linux, which
    // Settings → Runs limits; Gizai itself stays outside it.
    run_memory::start(st);
    // GA-369: no queue start while this computer is busy; a headless test run doesn't wait for the test machine
    if !test_run {
        st.run_memory.watch_cpu();
    }
    // Memory (GA-85): the notes agents kept in Claude Code's own memory come into Gizai's, each file once. Not in
    // headless test and screenshot runs: they run in your own home folder, with your Claude Code accounts.
    if !test_run {
        let st = st.clone();
        spawn_blocking(move || memory::import_claude(&st));
    }
    // Every minute Hersir's log says it is alive, with its runs at work and memory (GA-281).
    logs::watch(st.clone());
    quit::on_signals(st, app);
    // Hersir on your other computers (GA-325): keep-awake as the switch says, and the doorbell (Reverb), which waits
    // while this computer isn't signed in to Hersir Cloud.
    remote::start(st);
    // The terminal app's key (GA-404): made the first time Hersir starts, in the keychain (`terminal_client`). Not in a
    // headless test run without the file that stands in for the keychain: that run would write in your own.
    if !test_run || gizai_agents::secrets::fake_file().is_some() {
        let st = st.clone();
        spawn_blocking(move || match terminal_client::ensure(&st) {
            Ok(true) => eprintln!("hersir: made the terminal key, in the keychain"),
            Ok(false) => {}
            Err(e) => eprintln!("hersir: the terminal app can't connect: its key couldn't be made: {e}"),
        });
    }
    // Desktop notifications: the Inbox is watched from now on (what is in it now counts as seen).
    spawn(notifications::watch(st.clone()));
    // The MCP server chat turns reach Gizai's tools through, and the terminal app's calls.
    {
        let st = st.clone();
        spawn(async move {
            if let Err(e) = mcp::start(&st) {
                eprintln!("hersir: the chat tools socket {} could not start: {e}", st.mcp_socket.display());
            }
        });
    }
    // The Chief's copies of the projects' code: the missing ones are made now, so the first answer rarely
    // waits for them, and copies that no longer belong go.
    {
        let st = st.clone();
        spawn(async move { code::startup(&st).await });
    }
    // The pull request check: at start and every two minutes, cards in Review (and open pull requests) hear
    // what happened on GitHub (asked when git shows something moved); a merge moves its card on.
    {
        let st = st.clone();
        spawn(async move {
            let mut tick = tokio::time::interval(pulls::CHECK_EVERY);
            loop {
                tick.tick().await;
                let _ = pulls::check_all(&st).await;
            }
        });
    }
    // The release check: 20 seconds after start, then every ten minutes, Gizai asks GitHub for the latest
    // release when a check is due (Check for new releases is on, and the last check is six hours old).
    // Headless test and screenshot runs don't ask GitHub, unless they point the check at a fake release.
    if !test_run || gizai_agents::os::hersir_var("RELEASES_URL").is_some() {
        let st = st.clone();
        spawn(async move {
            tokio::time::sleep(update::FIRST_CHECK_AFTER).await;
            let mut tick = tokio::time::interval(update::TICK);
            loop {
                tick.tick().await;
                update::tick(&st, gizai_core::ids::now_ms()).await;
            }
        });
    }
    // The check of app.hersir.dev (GA-401, remote::check_web): 2 minutes after start, then every ten minutes,
    // Hersir checks the PWA app.hersir.dev serves against its signed release when a check is due (Use from other
    // devices is on, and the last check is a day old, or an hour when it didn't pass). The hours the computer
    // slept count too. Headless test and screenshot runs don't check, unless HERSIR_WEB_URL points it at a local
    // server.
    if !test_run || gizai_agents::os::hersir_var("WEB_URL").is_some() {
        let st = st.clone();
        spawn(async move {
            tokio::time::sleep(remote::check_web::FIRST_CHECK_AFTER).await;
            let mut tick = tokio::time::interval(remote::check_web::TICK);
            loop {
                tick.tick().await;
                let st = st.clone();
                let _ = tokio::task::spawn_blocking(move || remote::check_web::tick(&st, gizai_core::ids::now_ms())).await;
            }
        });
    }
    // Housekeeping once a day while Gizai runs (opening the data did it at start). The hourly tick goes by the wall
    // clock, so the hours the computer slept count too.
    {
        let st = st.clone();
        spawn(async move {
            let hour = std::time::Duration::from_secs(60 * 60);
            let mut last = gizai_core::ids::now_ms();
            let mut tick = tokio::time::interval_at(tokio::time::Instant::now() + hour, hour);
            loop {
                tick.tick().await;
                let now = gizai_core::ids::now_ms();
                if now - last >= gizai_core::housekeeping::EVERY_MS {
                    last = now;
                    let st = st.clone();
                    let _ = tokio::task::spawn_blocking(move || housekeeping(&st.db, &st.data_dir)).await;
                }
            }
        });
    }
    // Backups (GA-216): 2 minutes after start, then every hour, a daily or weekly snapshot is made when this
    // computer's newest one in the backups folder is a day or a week old. The hour goes by the wall clock, looked
    // at every 5 minutes, so the hours the computer slept count too.
    {
        let st = st.clone();
        spawn(async move {
            tokio::time::sleep(backups::FIRST_CHECK_AFTER).await;
            let mut last = None;
            let mut tick = tokio::time::interval(backups::TICK);
            loop {
                tick.tick().await;
                let now = gizai_core::ids::now_ms();
                if !backups::check_due(last, now) {
                    continue;
                }
                last = Some(now);
                let st = st.clone();
                let _ = tokio::task::spawn_blocking(move || backups::check_schedule(&st, now)).await;
            }
        });
    }
    // Cloud Backup (GA-359), on the same ticks: 2 minutes after start, then every hour by the wall clock, the plan
    // is asked for again, and a daily cloud backup is made when the last one is a day old and something changed.
    // Headless test and screenshot runs leave Hersir Cloud alone.
    if !test_run {
        let st = st.clone();
        spawn(async move {
            tokio::time::sleep(backups::FIRST_CHECK_AFTER).await;
            let mut last = None;
            let mut tick = tokio::time::interval(backups::TICK);
            loop {
                tick.tick().await;
                let now = gizai_core::ids::now_ms();
                if !backups::check_due(last, now) {
                    continue;
                }
                last = Some(now);
                let st = st.clone();
                let _ = tokio::task::spawn_blocking(move || cloud::hourly(&st, now)).await;
            }
        });
    }
    // Once a minute the agents take cards that had to wait (the run limit was full, Gizai just started), and the
    // Chief checks the board when its interval has passed; only new findings start it. The cards start on
    // their own (GA-191): the board check doesn't wait for a card's fetch and install.
    {
        let state = st.clone();
        spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(60));
            loop {
                tick.tick().await;
                let st = state.clone();
                spawn(async move { runs::pull(&st).await; });
                let _ = board::tick(&state, gizai_core::ids::now_ms()).await;
            }
        });
    }
}

/// Ends the engine, as the last thing its program does: it waits until everything has ended. A quit that may still wait
/// for agents at work and the quit's backup asks `quit::waits` first; here they end at once.
pub fn end(st: &AppState) {
    // agents still at work and every terminal end now, at the same time, so none outlives Gizai; then what is
    // still in the agent runs' slice (GA-211)
    let terminals = quit::end_terminals(st);
    quit::end_agents(st);
    quit::end_slice(st);
    let _ = terminals.join();
    mcp::remove_socket(st);
    // its devices hear that this host quit, and Reverb's connection closes
    remote::stop(st);
    // an update that is building stops (its source and build so far are kept for the next one)
    update::on_exit(st);
    // last, Hersir's log says it quit, and the next start reports no unexpected end (GA-281)
    logs::quit();
}
