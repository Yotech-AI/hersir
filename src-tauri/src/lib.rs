//! Hersir's app: its window, tray and menu, the Tauri commands, and what only a window needs, around the engine
//! (`hersir-engine`, GA-440), which holds the data, agents' runs, the Chief's chat and everything else that works in the
//! background, and knows no Tauri.
//!
//! The engine's modules have their names here too, so the commands, `remote::dispatch`, the tests and the examples find
//! everything in `gizai_lib`.
mod commands;
mod desktop;
pub mod glass;
pub mod navigation;
// Keeps WebKitGTK 2.54.1 from crashing Gizai on a paste with an empty clipboard (GA-222).
#[cfg(target_os = "linux")]
pub mod paste_guard;
mod tour;
mod unsaved;
mod web_content;
pub mod webview_storage;

use gizai_agents::env;
use serde::Serialize;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, Runtime};

pub use hersir_engine::{
    App, AppState, BACKGROUND, app, ask_lead, background_start, backup_data_dir, backups, bitbucket, board, chat, claude_desktop, client, clis, code,
    data_label, folders, git, github, hand, housekeeping, limits, lock_data_dir, mcp, mcp_servers, memory, notifications, onboarding, open,
    open_state, pending, pulls, quit, readable, restore, run_cpu, run_memory, runs, runtime, shell_path, stream, take_data_dir, terminal_app, tools,
    update, worktrees,
};
#[doc(hidden)]
pub use hersir_engine::{test_state, test_task};

/// The engine's modules that have Tauri commands, with them beside (`commands/<module>.rs`). Whole modules, so the macros
/// Tauri makes for each command come along: `generate_handler!` needs them at the command's path.
macro_rules! with_commands {
    ($($module:ident),* $(,)?) => {
        $(pub mod $module {
            pub use crate::commands::$module::*;
            pub use hersir_engine::$module::*;
        })*
    };
}
with_commands!(changes, chief_terminal, cloud, devdocs, docs_server, editor, pasted, terminal, terminal_client);
pub use commands::screenshots;

/// Hersir's own log (GA-281): the engine's, with its commands. Its first line names the window's WebKitGTK too, which only
/// the app can ask, so `start` and `system` tell the engine's log first.
pub mod logs {
    use std::path::{Path, PathBuf};

    use hersir_engine::logs as engine;

    pub use crate::commands::logs::*;
    pub use hersir_engine::logs::*;

    pub fn start(data_dir: &Path, redirect: bool) -> Result<PathBuf, String> {
        name_web_view();
        engine::start(data_dir, redirect)
    }

    pub fn system() -> String {
        name_web_view();
        engine::system()
    }

    fn name_web_view() {
        if let Some(version) = crate::web_content::version() {
            engine::web_view(version);
        }
    }
}

/// Hersir on your other computers (GA-325): the engine's `remote` with its commands, and the two parts that know the
/// window's commands: what a host runs for its devices and for the terminal app (`dispatch`), and the window's
/// `invoke_handler` (`invoke`).
pub mod remote {
    pub mod dispatch;
    pub mod invoke;

    pub use crate::commands::remote::*;
    pub use hersir_engine::remote::*;

    pub mod directory {
        pub use crate::commands::remote::directory::*;
        pub use hersir_engine::remote::directory::*;
    }

    pub mod forward {
        pub use super::invoke::{handler, open_here};
        pub use crate::commands::remote::forward::*;
        pub use hersir_engine::remote::forward::*;
    }
}

#[derive(Serialize)]
pub struct AppInfo {
    pub version: String,
    pub data_dir: String,
    pub selftest: bool,
    pub you_id: String,
    pub start_route: Option<String>,
    /// Which extra self-test to run (HERSIR_SELFTEST_MODE), e.g. "run".
    pub selftest_mode: Option<String>,
    /// Set when this Gizai runs on data other than the usual folder (a dev build, a test): see `data_label`.
    pub data_label: Option<String>,
}

/// Memory only: on the async runtime.
#[tauri::command]
async fn app_info(st: tauri::State<'_, AppState>) -> Result<AppInfo, String> {
    Ok(AppInfo {
        version: env!("CARGO_PKG_VERSION").into(),
        data_dir: st.data_dir.display().to_string(),
        selftest: env::var("HERSIR_SELFTEST").is_some(),
        you_id: st.you_id.clone(),
        start_route: env::var("HERSIR_ROUTE").filter(|r| !r.is_empty()),
        selftest_mode: env::var("HERSIR_SELFTEST_MODE").filter(|m| !m.is_empty()),
        data_label: data_label(&st.data_dir),
    })
}

/// Writes the UI's self-test report (used by scripts/smoke-cage.sh). No-op unless HERSIR_SELFTEST is set. The file is
/// written off the main thread.
#[tauri::command]
async fn selftest_report(json: String) -> Result<(), String> {
    match env::var("HERSIR_SELFTEST") {
        Some(path) => tauri::async_runtime::spawn_blocking(move || std::fs::write(path, json)).await.map_err(|e| e.to_string())?
            .map_err(|e| e.to_string()),
        None => Ok(()),
    }
}

/// The page quits Gizai (Settings' Quit Gizai completely, a self-test's end): it has no unsaved text to save first.
/// On the main thread, in order with `unsaved`'s commands: quitting goes after the page's last word on unsaved text. It
/// does no database or file work: ending the app happens in `run`'s exit, which backs up first with On quit on.
#[tauri::command]
fn exit_app(app: AppHandle, code: i32) {
    unsaved::settle();
    if let Some(st) = app.try_state::<AppState>() {
        st.backups.quit_completely();
    }
    app.exit(code);
}

/// GA-404: `exit_app` from the terminal app (`remote::dispatch`'s `LOCAL`) quits as the tray's Quit Hersir completely
/// does: the terminal doesn't know the window's unsaved text, so the page saves it first or asks (`unsaved`), then
/// agents at work stop, and with On quit on Hersir backs up. Any runtime: a test's mock one too.
fn exit_app_from_terminal<Rt: Runtime>(app: AppHandle<Rt>, code: i32) {
    if let Some(st) = app.try_state::<AppState>() {
        st.backups.quit_completely();
    }
    app.exit(code);
}

/// Hersir's identifier (tauri.conf.json's): the macOS app bundle's id, on Windows the AppUserModelID its Start menu
/// shortcut and notifications carry, and on Linux the start of the single-instance name (`instance_id`). It was
/// ai.gizai.app before 0.17.0 (GA-248; see `webview_storage`).
pub const APP_ID: &str = "dev.hersir.app";

// The data folder (HERSIR_DATA_DIR, else GIZAI_DATA_DIR, else the usual one), the usual one and its two names, and the
// key that names a data folder: in gizai-mcp since GA-404, so `hersir-tui` finds them without linking Hersir.
pub use gizai_mcp::{data_dir, data_dir_key, data_dir_names, default_data_dir};

/// The D-Bus name that keeps Gizai to one window per data folder, so a test Gizai with its own data can run
/// next to the one you use.
pub fn instance_id(dir: &std::path::Path) -> String {
    format!("{APP_ID}.d{}", data_dir_key(dir))
}

/// Hersir's app as the engine sees it (`App`): its window, its desktop notifications and its exit.
struct Window {
    app: AppHandle,
    /// A headless test or screenshot run (`test_run`): its notifications aren't shown.
    test_run: bool,
}

impl Window {
    fn of(app: &AppHandle) -> Arc<dyn App> {
        Arc::new(Window { app: app.clone(), test_run: test_run() })
    }
}

impl App for Window {
    fn tell(&self, note: runs::Note) {
        let app = &self.app;
        let (name, payload) = note.event();
        let _ = app.emit(&name, payload);
    }

    fn show(&self, notice: notifications::Notice) {
        desktop::show(&self.app, notice, self.test_run);
    }

    fn away(&self) -> bool {
        desktop::window_away(&self.app)
    }

    /// As every way to quit: `RunEvent::ExitRequested` comes first (`run`).
    fn quit(&self, code: i32) {
        self.app.exit(code);
    }
}

/// Headless test and screenshot runs (scripts/ui-test.sh, scripts/shot-cage.sh).
fn test_run() -> bool {
    ["HERSIR_SELFTEST", "HERSIR_ROUTE"].iter().any(|v| env::var_os(v).is_some())
}

/// Brings the main window back: unminimised, shown and focused. The tray's Open Gizai, starting Gizai again, the Dock
/// icon on macOS and a click on a notification.
pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// The tray icon: top right in Omarchy's Waybar, in the menu bar on macOS, in the notification area of the taskbar on
/// Windows. A click opens its menu (on Linux a click always does): Open Gizai, and Quit Gizai completely, which goes
/// through `app.exit` like `exit_app`, so agents at work are stopped first (and with On quit on, Gizai backs up before
/// it exits: see `backups`). On Linux it needs libayatana-appindicator (or
/// the older libappindicator); without it there is no tray icon, and starting Gizai again brings the window back.
fn tray(app: &tauri::App) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem};
    use tauri::tray::TrayIconBuilder;
    #[cfg(target_os = "linux")]
    if !appindicator_found() {
        eprintln!("hersir: no tray icon: libayatana-appindicator isn't installed (Arch and Omarchy: libayatana-appindicator; Debian and Ubuntu: libayatana-appindicator3-1)");
        return Ok(());
    }
    let open = MenuItem::with_id(app, "open", "Open Hersir", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Hersir completely", true, None::<&str>)?;
    // Hersir on your other computers (GA-325): the switch Use from other devices
    let remote = match app.try_state::<AppState>() {
        Some(st) => Some(remote_item(app, st.inner())?),
        None => None,
    };
    let menu = match &remote {
        Some(r) => Menu::with_items(app, &[&open, r, &quit])?,
        None => Menu::with_items(app, &[&open, &quit])?,
    };
    // macOS: Gizai's glyph in black, a template the menu bar colours for its light or dark look
    #[cfg(target_os = "macos")]
    let icon = TrayIconBuilder::with_id("gizai").icon(tauri::include_image!("icons/tray-template.png")).icon_as_template(true);
    #[cfg(not(target_os = "macos"))]
    let icon = TrayIconBuilder::with_id("gizai").icon(tauri::include_image!("icons/64x64.png"));
    icon
        .tooltip("Hersir")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, e| match e.id().as_ref() {
            "open" => show_main(app),
            "remote" => {
                if let Some(st) = app.try_state::<AppState>() {
                    remote::tray_clicked(st.inner());
                }
            }
            "quit" => {
                if let Some(st) = app.try_state::<AppState>() {
                    st.backups.quit_completely();
                }
                app.exit(0)
            }
            _ => {}
        })
        .build(app)?;
    Ok(())
}

/// The tray's switch Use from other devices, made once with the tray. `Remote` keeps only a function that sets its text
/// (`TrayText`), never the item.
fn remote_item(app: &tauri::App, st: &AppState) -> tauri::Result<tauri::menu::MenuItem<tauri::Wry>> {
    let item = tauri::menu::MenuItem::with_id(app, "remote", remote::tray_text(remote::is_on(st)), true, None::<&str>)?;
    let (handle, shown) = (app.handle().clone(), item.clone());
    // handed to the main thread without waiting for it (`set_text` itself waits): at quit the main thread waits for the
    // doorbell's thread (`doorbell::stop`), which sets the text as its connection ends
    st.remote.set_tray_text(Box::new(move |text| {
        let shown = shown.clone();
        let _ = handle.run_on_main_thread(move || {
            let _ = shown.set_text(text);
        });
    }));
    Ok(item)
}

/// macOS: the id of the app menu's own Quit item (see `mac_menu`).
#[cfg(target_os = "macos")]
const MAC_QUIT: &str = "gizai-quit";

/// macOS: Tauri's usual menu bar (Gizai, File, Edit, View, Window, Help: Cmd+W closes the window, which hides it), with
/// the app menu's last item, Quit (Cmd+Q), swapped for Gizai's own. The usual Quit ends the app at once, past
/// `RunEvent::ExitRequested`, so agents at work would be ended rather than stopped first.
#[cfg(target_os = "macos")]
fn mac_menu(app: &AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{Menu, MenuItem};
    let menu = Menu::default(app)?;
    if let Some(app_menu) = menu.items()?.first().and_then(|m| m.as_submenu()) {
        let n = app_menu.items()?.len();
        if n > 0 {
            app_menu.remove_at(n - 1)?;
        }
        app_menu.append(&MenuItem::with_id(app, MAC_QUIT, "Quit Hersir", true, Some("CmdOrCtrl+Q"))?)?;
    }
    Ok(menu)
}

/// Whether the tray's library loads: the tray (libappindicator-sys) panics without it. It stays loaded; the tray loads
/// the same one.
#[cfg(target_os = "linux")]
fn appindicator_found() -> bool {
    ["libayatana-appindicator3.so.1", "libappindicator3.so.1"].iter().any(|name| {
        let Ok(name) = std::ffi::CString::new(*name) else { return false };
        // SAFETY: dlopen with a NUL-terminated name; the handle is kept, never closed.
        !unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL) }.is_null()
    })
}

/// Hersir was started again on the same data (the launcher, the hersir command): its window comes forward, also when it
/// was closed (hidden), unless that start asked for `--background` (GA-404): then nothing changes.
fn started_again(app: &AppHandle, args: &[String]) {
    if !background_start(args) {
        show_main(app);
    }
}

/// Starts Hersir: its window shows, or with `background` (`hersir --background`, GA-404) it is made hidden, as after
/// closing it.
pub fn run(background: bool) {
    // A panic writes its message, place and a backtrace in Hersir's log first (GA-281; on stderr until the log starts).
    logs::panic_hook();
    let dir = data_dir();
    let _ = std::fs::create_dir_all(&dir); // so the instance id names the folder the same way from the first start
    // The window's storage from before the app id was dev.hersir.app comes along, before the window opens (GA-248).
    webview_storage::carry_at_start(&dir);
    // Windows: Gizai's identity (the Start menu shortcut has it too): its notifications show as Gizai's, and the taskbar
    // groups its window with the shortcut. Before any window opens.
    #[cfg(windows)]
    {
        let id: Vec<u16> = APP_ID.encode_utf16().chain([0]).collect();
        // SAFETY: a NUL-terminated wide string that lives across the call.
        unsafe { windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(id.as_ptr()) };
    }
    // GA-404: `hersir --background`: the window is made hidden, as after closing it
    let mut context = tauri::generate_context!();
    if background {
        for w in context.config_mut().app.windows.iter_mut().filter(|w| w.label == "main") {
            w.visible = false;
        }
    }
    let builder = tauri::Builder::default();
    // Starting Gizai again on the same data (the launcher, the gizai command) brings the open window forward, also when
    // it was closed (hidden): on a desktop without a tray, that is how the window comes back. Not for a start with
    // --background (GA-404): it changes nothing.
    #[cfg(target_os = "linux")]
    let builder = builder.plugin(tauri_plugin_single_instance::Builder::new()
        .dbus_id(instance_id(&dir))
        .callback(|app, args, _cwd| started_again(app, &args))
        .build());
    // macOS and Windows: the plugin keys the instance by the app's identifier, not by the data folder, so with it a second
    // Gizai on any data would only bring the first one's window forward and quit. Only the Gizai on the usual data uses
    // it; one on other data (HERSIR_DATA_DIR: a dev build, a test) runs next to it, and a second one on that same data
    // stops at the data folder's lock ("Gizai is already running with the data in …").
    #[cfg(not(target_os = "linux"))]
    let builder = match data_label(&dir) {
        None => builder.plugin(tauri_plugin_single_instance::Builder::new().callback(|app, args, _cwd| started_again(app, &args)).build()),
        Some(_) => builder,
    };
    // macOS: the app menu's Quit (Cmd+Q) quits like Quit Gizai completely, so agents at work are stopped first.
    #[cfg(target_os = "macos")]
    let builder = builder.menu(mac_menu).on_menu_event(|app, e| {
        if e.id().as_ref() == MAC_QUIT {
            if let Some(st) = app.try_state::<AppState>() {
                st.backups.quit_completely();
            }
            app.exit(0);
        }
    });
    // The benchmark harness (GA-188, scripts/perf.sh): in a perf run (HERSIR_SELFTEST_MODE=perf:…) the page counts its
    // backend calls from the first one (src/lib/perf.ts). The init script runs before any of the page's own scripts.
    let perf_run = env::var("HERSIR_SELFTEST_MODE").is_some_and(|m| m.starts_with("perf:"));
    let builder = if perf_run {
        builder.plugin(tauri::plugin::Builder::<_, ()>::new("gizai-perf").js_init_script("window.__GIZAI_PERF__ = true;").build())
    } else {
        builder
    };
    builder
        // The main window stays on Hersir's own pages: a link that slips through opens nothing in it (GA-362).
        .plugin(navigation::guard())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        // The window may only read the clipboard's text (capabilities/default.json): a terminal's Ctrl+Shift+V on Linux.
        // Its image is read in Rust (pasted.rs), for an image pasted into the Chief Chat.
        .plugin(tauri_plugin_clipboard_manager::init())
        .setup(move |app| {
            if let (Some(label), Some(w)) = (data_label(&dir), app.get_webview_window("main")) {
                let _ = w.set_title(&format!("Hersir ({label} data)"));
            }
            let test_run = test_run();
            let window = Window::of(app.handle());
            // The engine works on Tauri's runtime: one runtime in Hersir.
            runtime::give(tauri::async_runtime::handle().inner().clone());
            // The data folder's lock first: a Hersir refused here (another one holds this data folder, from another login
            // session) says so where it was started, and keeps no log.
            let lock = match take_data_dir(&dir) {
                Ok(lock) => lock,
                Err(e) => {
                    eprintln!("hersir: {e}");
                    web_content::end(app.handle());
                    std::process::exit(1);
                }
            };
            // Hersir's own log (GA-281), before the database opens, so the start's own lines are in it. A release build
            // outside a headless test or screenshot run prints into it from now on; test runs (scripts/ui-test.sh reads
            // their stderr) and debug builds print to stderr as before.
            if let Err(e) = logs::start(&dir, !cfg!(debug_assertions) && !test_run) {
                eprintln!("hersir: Hersir keeps no log of this start: {e}");
            }
            let state = match open(dir.clone(), window.clone(), lock) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("hersir: {e}");
                    // it ends on purpose: the next start reports no unexpected end
                    logs::quit();
                    web_content::end(app.handle());
                    std::process::exit(1);
                }
            };
            app.manage(state.clone());
            // Memory for agent runs (GA-202): from now on agent processes start in this Gizai's own slice on Linux, which
            // Settings → Runs limits; Gizai itself stays outside it.
            run_memory::start(&state);
            // GA-369: no queue start while this computer is busy; a headless test run doesn't wait for the test machine
            if !test_run {
                state.run_memory.watch_cpu();
            }
            // Memory (GA-85): the notes agents kept in Claude Code's own memory come into Gizai's, each file once. Not in
            // headless test and screenshot runs: they run in your own home folder, with your Claude Code accounts.
            if !test_run {
                let st = state.clone();
                tauri::async_runtime::spawn_blocking(move || memory::import_claude(&st));
            }
            // Every minute Hersir's log says it is alive, with its runs at work and memory (GA-281).
            logs::watch(state.clone());
            quit::on_signals(&state, &window);
            // The tray icon, with Open Gizai and Quit Gizai completely: closing the window only hides it.
            if let Err(e) = tray(app) {
                eprintln!("hersir: the tray icon could not start: {e}");
            }
            // Hersir on your other computers (GA-325): keep-awake as the switch says, and the doorbell (Reverb), which waits
            // while this computer isn't signed in to Hersir Cloud. As a host, it runs its devices' calls through the
            // allowlist (GA-373, `remote::dispatch`): the same commands as the window's, below.
            state.remote.set_handler(remote::dispatch::handler(remote::dispatch::tauri_runner(app.handle().clone())));
            remote::start(&state);
            // The terminal app (GA-404): its calls on the socket run the window's commands, Remote's allowlist and this
            // computer's own (`dispatch::LOCAL`), as the terminal ("Terminal", scope full).
            state.clients.set_handler(remote::dispatch::terminal_handler(remote::dispatch::terminal_runner(app.handle().clone())));
            // Its key: made the first time Hersir starts, in the keychain (`terminal_client`). Not in a headless test run
            // without the file that stands in for the keychain: that run would write in your own.
            if !test_run || gizai_agents::secrets::fake_file().is_some() {
                let st = state.clone();
                tauri::async_runtime::spawn_blocking(move || match terminal_client::ensure(&st) {
                    Ok(true) => eprintln!("hersir: made the terminal key, in the keychain"),
                    Ok(false) => {}
                    Err(e) => eprintln!("hersir: the terminal app can't connect: its key couldn't be made: {e}"),
                });
            }
            // Desktop notifications: the Inbox is watched from now on (what is in it now counts as seen).
            tauri::async_runtime::spawn(notifications::watch(state.clone()));
            // The MCP server chat turns reach Gizai's tools through.
            {
                let st = state.clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(e) = mcp::start(&st) {
                        eprintln!("hersir: the chat tools socket {} could not start: {e}", st.mcp_socket.display());
                    }
                });
            }
            // The Chief's copies of the projects' code: the missing ones are made now, so the first answer rarely
            // waits for them, and copies that no longer belong go.
            {
                let st = state.clone();
                tauri::async_runtime::spawn(async move { code::startup(&st).await });
            }
            // The pull request check: at start and every two minutes, cards in Review (and open pull requests) hear
            // what happened on GitHub (asked when git shows something moved); a merge moves its card on.
            {
                let st = state.clone();
                tauri::async_runtime::spawn(async move {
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
                let st = state.clone();
                tauri::async_runtime::spawn(async move {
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
                let st = state.clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(remote::check_web::FIRST_CHECK_AFTER).await;
                    let mut tick = tokio::time::interval(remote::check_web::TICK);
                    loop {
                        tick.tick().await;
                        let st = st.clone();
                        let _ = tokio::task::spawn_blocking(move || remote::check_web::tick(&st, gizai_core::ids::now_ms())).await;
                    }
                });
            }
            // Housekeeping once a day while Gizai runs (open_state did it at start). The hourly tick goes by the wall
            // clock, so the hours the computer slept count too.
            {
                let st = state.clone();
                tauri::async_runtime::spawn(async move {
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
                let st = state.clone();
                tauri::async_runtime::spawn(async move {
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
                let st = state.clone();
                tauri::async_runtime::spawn(async move {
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
            tauri::async_runtime::spawn(async move {
                let mut tick = tokio::time::interval(std::time::Duration::from_secs(60));
                loop {
                    tick.tick().await;
                    let st = state.clone();
                    tauri::async_runtime::spawn(async move { runs::pull(&st).await; });
                    let _ = board::tick(&state, gizai_core::ids::now_ms()).await;
                }
            });
            Ok(())
        })
        // GA-373: the window's commands run here, or on the host the window shows (`remote::forward`)
        .invoke_handler(remote::forward::handler(tauri::generate_handler![
            app_info, glass::glass_support, selftest_report, tour::tour_still, tour::tour_steps, exit_app, unsaved::set_unsaved_edits, unsaved::close_answer,
            #[cfg(target_os = "linux")] paste_guard::selftest_paste,
            logs::get_logs_info, logs::open_logs_folder, logs::dismiss_unexpected_end, logs::selftest_panic,
            commands::list_mcp_servers, commands::save_mcp_server, commands::remove_mcp_server, commands::list_mcp_tools,
            commands::scan_claude_code_mcp, commands::import_mcp_servers, commands::mcp_sign_in, commands::mcp_sign_out,
            commands::claude_desktop_status, commands::claude_desktop_connect, commands::claude_desktop_disconnect,
            commands::agent_mcp, commands::save_agent_mcp, commands::agent_cli_tools, commands::save_agent_cli_tools, commands::ask_cli_tools,
            commands::browser_entry, commands::save_browser_entry, commands::list_browser_tools,
            commands::list_clients, commands::get_client, commands::save_client, commands::archive_client,
            commands::list_contacts, commands::save_contact, commands::remove_contact, commands::list_users, commands::add_user,
            commands::list_projects, commands::get_project, commands::save_project, commands::project_team_move,
            commands::list_tasks, commands::get_task, commands::create_task, commands::update_task, commands::move_task,
            commands::set_task_labels, commands::get_builds_on, commands::add_builds_on, commands::remove_builds_on,
            commands::task_activity, commands::list_comments, commands::add_comment,
            commands::list_archived_tasks, commands::archive_task, commands::restore_task,
            commands::move_tasks, commands::archive_tasks, commands::restore_tasks,
            commands::list_teams, commands::get_team, commands::check_repo,
            commands::list_docs, commands::get_doc, commands::create_doc, commands::save_doc, commands::rename_doc,
            commands::doc_versions, commands::doc_version_body, commands::agent_notes, commands::memory_enabled, commands::set_memory_enabled,
            commands::memory_notes, commands::memory_create, commands::memory_move, commands::memory_search, commands::memory_recent,
            commands::ask_lead_enabled, commands::set_ask_lead_enabled,
            commands::add_files, commands::list_files, commands::remove_file, commands::open_file,
            commands::add_team, commands::add_agent, commands::update_agent, commands::set_agent_status, commands::check_agent_folders,
            commands::rename_state, commands::add_state, commands::set_column, commands::add_column_agent, commands::remove_column_agent,
            commands::column_removal, commands::remove_state, commands::list_labels, commands::save_label, commands::remove_label,
            commands::add_branch, commands::remove_branch, commands::role_template, commands::role_tools,
            commands::check_team_export, commands::save_team_template, commands::team_templates, commands::preview_team_template,
            commands::import_team_template,
            commands::detect_claude, commands::get_settings, commands::save_settings, commands::start_run, commands::continue_run,
            commands::continue_after_run_for_me, commands::stop_run,
            commands::list_runs, commands::run_events, commands::run_commits, commands::live_runs, commands::suggest_agent, commands::get_agent, commands::claude_models, commands::list_clis, commands::save_clis, commands::find_clis, commands::agent_stats, commands::agent_runs, commands::agent_next_task,
            commands::usage_summary, commands::you_id, commands::project_time, commands::subscription_limits,
            commands::list_chat_threads, commands::get_chat_thread, commands::pinned_chats, commands::pin_chat, commands::unpin_chat, commands::rename_chat,
            commands::search_chat_threads, commands::chat_messages, commands::chat_messages_page, commands::send_chat, commands::stop_chat, commands::chat_live, commands::chat_agent,
            commands::dismiss_chat, commands::chat_queue, commands::edit_queued_chat, commands::remove_queued_chat, commands::send_chat_queue,
            commands::check_files, commands::item_id, pasted::paste_clipboard_image,
            commands::set_chat_cli, commands::answer_chat_on, commands::chat_clis,
            commands::onboarding_pending, commands::finish_onboarding, commands::skip_onboarding,
            commands::scan_projects_folder, commands::projects_folder_guess,
            commands::pending_actions, commands::approve_pending_action, commands::approve_pending_actions, commands::discard_pending_action,
            commands::open_pull_request, commands::check_pull_request, commands::detect_gh,
            changes::card_changes, changes::card_file_diff, changes::run_changes,
            docs_server::docs_serve, devdocs::docs_index, devdocs::docs_source, devdocs::docs_commit,
            screenshots::list_screenshots, screenshots::screenshot_bytes,
            commands::github_status, commands::github_check, commands::github_login, commands::github_login_wait, commands::github_login_cancel,
            commands::bitbucket_status, commands::bitbucket_save_login, commands::bitbucket_remove_login, commands::bitbucket_check,
            commands::list_old_worktrees, commands::remove_old_worktrees, commands::remove_old_worktree_anyway,
            commands::update_status, commands::check_for_updates, commands::set_update_auto_check, commands::start_update,
            commands::stop_update, commands::restart_gizai,
            commands::backup_status, commands::save_backup_settings, commands::list_backups, commands::back_up_now,
            commands::start_restore, commands::restore_status, commands::cancel_restore, commands::restart_to_restore,
            commands::dismiss_restore_result,
            cloud::cloud_status, cloud::cloud_sign_in, cloud::cloud_cancel_sign_in, cloud::cloud_sign_out, cloud::cloud_make_key,
            cloud::cloud_confirm_recovery, cloud::cloud_enter_recovery, cloud::cloud_new_recovery, cloud::cloud_save_settings,
            cloud::cloud_back_up_now, cloud::cloud_list_backups, cloud::cloud_start_restore, cloud::cloud_computers,
            cloud::cloud_remove_computer, cloud::cloud_open_account, cloud::cloud_set_name,
            remote::remote_status, remote::remote_set, remote::remote_pair_start, remote::remote_pair_answer,
            remote::remote_pair_cancel, remote::remote_remove_device, remote::remote_disconnect_all, remote::remote_device_log,
            remote::hosts, remote::host_pair, remote::host_check_again, remote::forward::host_select,
            remote::host_notify_when_back, remote::directory::repo_elsewhere,
            editor::editor_folders, editor::editor_list, editor::editor_read, editor::editor_write, editor::editor_create,
            editor::editor_rename, editor::editor_delete, editor::editor_files, editor::editor_search, editor::editor_git,
            editor::editor_versions, editor::editor_apps, editor::open_in_app, editor::editor_main, editor::editor_fetch,
            editor::editor_update,
            editor::start_by_hand, editor::hand_card, editor::hand_commit, editor::hand_push, editor::hand_over,
            terminal::terminal_list, terminal::terminal_open, terminal::terminal_attach, terminal::terminal_input,
            terminal::terminal_resize, terminal::terminal_ack, terminal::terminal_rename, terminal::terminal_close,
            terminal_client::terminal_client_status, terminal_client::terminal_client_new_key,
            chief_terminal::chief_terminal_open, chief_terminal::chief_terminal_thread, chief_terminal::chief_terminal_list,
        ]))
        .build(context)
        .expect("error while building Hersir")
        .run(|app, event| {
            // Quitting with unsaved text in the doc page's or the Memory page's editor: the page saves it first, or
            // asks (see `unsaved`). Then, with agents at work (runs or a chat answer): stop them first, then quit (a
            // second request quits at once). Then, for Quit Gizai completely with On quit on: back up first, at most 5
            // minutes (see `backups`; a second request quits at once).
            if let tauri::RunEvent::ExitRequested { api, code, .. } = &event
                && (unsaved::quit_waits(app, code.unwrap_or(0))
                    || quit::waits(app.state::<AppState>().inner(), &Window::of(app), code.unwrap_or(0)))
            {
                api.prevent_exit();
            }
            // Closing the window (Super+W on Omarchy, its X button, Cmd+W on macOS, Alt+F4 on Windows) only hides it:
            // Gizai keeps running in the tray, with its agents, heartbeats, chat and MCP socket, and the hidden window
            // keeps its page. Quitting is the tray's or Settings' Quit Gizai completely, Cmd+Q on macOS or a signal; Exit
            // ends the page process (see `quit`). macOS's own Quit (the Dock's, logging out) and Windows logging off
            // skip the first step and come straight to Exit, where agents at work end at once. With unsaved text in an
            // editor, the window hides once the page has saved it (or asked: see `unsaved`).
            if let tauri::RunEvent::WindowEvent { label, event: tauri::WindowEvent::CloseRequested { api, .. }, .. } = &event
                && label == "main"
            {
                api.prevent_close();
                if !unsaved::close_waits(app)
                    && let Some(w) = app.get_webview_window("main")
                {
                    let _ = w.hide();
                }
            }
            // macOS: clicking the Dock icon shows the window again.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = &event {
                show_main(app);
            }
            if let tauri::RunEvent::Exit = event {
                web_content::end(app);
                // agents still at work and every terminal end now, at the same time, so none outlives Gizai; then what is
                // still in the agent runs' slice (GA-211)
                let terminals = quit::end_terminals(app.state::<AppState>().inner());
                quit::end_agents(app.state::<AppState>().inner());
                quit::end_slice(app.state::<AppState>().inner());
                let _ = terminals.join();
                mcp::remove_socket(app.state::<AppState>().inner());
                // its devices hear that this host quit, and Reverb's connection closes
                remote::stop(app.state::<AppState>().inner());
                // an update that is building stops (its source and build so far are kept for the next one)
                update::on_exit(app.state::<AppState>().inner());
                // last, Hersir's log says it quit, and the next start reports no unexpected end (GA-281)
                logs::quit();
            }
        });
}
