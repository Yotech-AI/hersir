//! The real desktop (`App::show` and `App::away`): notify-rust, and Hersir's main window. When something notifies is
//! `notifications`' to say.
use tauri::{AppHandle, Manager};

use crate::notifications::Notice;

/// Shows a notification. In a headless test or screenshot run (`test_run`) it is only written to stderr.
pub fn show(app: &AppHandle, n: Notice, test_run: bool) {
    if test_run {
        eprintln!("hersir: notification (not shown in a test run): {} ({})", n.title, n.route);
        return;
    }
    let app = app.clone();
    // Talking to the notification server blocks, and so does waiting for a click: on a thread of its own.
    let _ = std::thread::Builder::new().name("hersir-notification".into()).spawn(move || show_now(&app, n));
}

/// Whether the main window is hidden, minimised or not focused.
pub fn window_away(app: &AppHandle) -> bool {
    let Some(w) = app.get_webview_window("main") else { return true };
    !w.is_visible().unwrap_or(false) || w.is_minimized().unwrap_or(false) || !w.is_focused().unwrap_or(false)
}

/// A click on a notification: the window shows, on the card or the chat.
#[cfg(not(target_os = "macos"))]
fn open(app: &AppHandle, route: &str) {
    crate::show_main(app);
    // no route (a computer that is back): the window shows as it was
    if route.is_empty() {
        return;
    }
    if let (Some(w), Ok(hash)) = (app.get_webview_window("main"), serde_json::to_string(route)) {
        let _ = w.eval(format!("window.location.hash = {hash}"));
    }
}

/// At most this many notifications wait for a click at once (each on a thread, until the notification closes): beyond
/// it a notification only informs.
#[cfg(not(target_os = "macos"))]
const MAX_WAITING: usize = 32;

/// Linux (freedesktop notifications, such as mako on Omarchy): the notification has a default action, which a click
/// invokes (mako: a left click). This thread waits for it until the notification closes.
#[cfg(all(unix, not(target_os = "macos")))]
fn show_now(app: &AppHandle, n: Notice) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static WAITING: AtomicUsize = AtomicUsize::new(0);
    let mut note = notify_rust::Notification::new();
    // install.sh's icon and desktop entry, hersir.svg and hersir.desktop (gizai's before 0.17.0, GA-248)
    note.appname("Hersir").summary(&n.title).body(&body_text(&n.body)).icon("hersir")
        .hint(notify_rust::Hint::DesktopEntry("hersir".into()))
        .action("default", "Open");
    let handle = match note.show() {
        Ok(h) => h,
        Err(e) => {
            eprintln!("hersir: a desktop notification couldn't be shown: {e}");
            return;
        }
    };
    if WAITING.fetch_add(1, Ordering::SeqCst) < MAX_WAITING {
        handle.wait_for_action(|action| {
            if action == "default" {
                open(app, &n.route);
            }
        });
    }
    WAITING.fetch_sub(1, Ordering::SeqCst);
}

/// Windows: a toast from Gizai (its AppUserModelID, `APP_ID`, which install.ps1's Start menu shortcut carries; without
/// that shortcut, as in a dev build, Windows shows no toast). A click on it while it shows opens the window on the card
/// or the chat; this thread waits for that until the toast goes (it times out into the notification centre, or is
/// dismissed). Gizai doesn't hear a click in the notification centre later.
#[cfg(windows)]
fn show_now(app: &AppHandle, n: Notice) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static WAITING: AtomicUsize = AtomicUsize::new(0);
    let mut note = notify_rust::Notification::new();
    note.app_id(crate::APP_ID).summary(&n.title).body(&n.body);
    let handle = match note.show() {
        Ok(h) => h,
        Err(e) => {
            eprintln!("hersir: a desktop notification couldn't be shown: {e}");
            return;
        }
    };
    if WAITING.fetch_add(1, Ordering::SeqCst) < MAX_WAITING {
        // a click on the toast itself (not a button: it has none) is the default response
        let _ = handle.wait_for_response(|r: &notify_rust::NotificationResponse| {
            if matches!(r, notify_rust::NotificationResponse::Default) {
                open(app, &n.route);
            }
        });
    }
    WAITING.fetch_sub(1, Ordering::SeqCst);
}

/// macOS: the notification only informs (a click shows nothing more): the tray's Open Gizai and the Dock icon bring the
/// window back. It comes from Gizai (`APP_ID`, Hersir.app's bundle id) when macOS knows Hersir.app, else from notify-rust's
/// stand-in, Finder. Whether it shows is up to System Settings → Notifications.
#[cfg(target_os = "macos")]
fn show_now(_app: &AppHandle, n: Notice) {
    static APP: std::sync::Once = std::sync::Once::new();
    APP.call_once(|| {
        let _ = notify_rust::set_application(crate::APP_ID);
    });
    let mut note = notify_rust::Notification::new();
    note.appname("Hersir").summary(&n.title).body(&n.body);
    if let Err(e) = note.show() {
        eprintln!("hersir: a desktop notification couldn't be shown: {e}");
    }
}

/// The text under the first line, safe for a notification server that reads markup there (most do, mako too): `&`, `<`
/// and `>` show as written.
#[cfg(all(unix, not(target_os = "macos")))]
fn body_text(text: &str) -> String {
    static MARKUP: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let markup = *MARKUP.get_or_init(|| notify_rust::get_capabilities().is_ok_and(|c| c.iter().any(|c| c == "body-markup")));
    if !markup {
        return text.to_string();
    }
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}
