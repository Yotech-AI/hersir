//! The window's WebKit: its version in Hersir's log, and its page process at Hersir's end.
//!
//! WebKitGTK's page process (WebKitWebProcess) can crash in its own teardown once Hersir's window goes away: its main
//! thread, in exit(), frees Mesa's GBM device while a compositor thread still releases its EGL state, and the heap breaks
//! (a WebKitGTK/Mesa bug, seen as WebKitWebProcess core dumps). So Hersir ends that process itself just before Hersir
//! exits, with WebKit's own call: an instant kill, which runs no teardown and leaves no core dump. Closing the window only
//! hides it, page and all. Signals quit the usual way, so they take that path too.
use tauri::AppHandle;
#[cfg(target_os = "linux")]
use tauri::Manager;

/// WebKitGTK and its version, for the first line of Hersir's log (`logs::system`). macOS and Windows: None, their web view
/// comes with the system, which that line names.
pub fn version() -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        // SAFETY: plain calls without arguments into WebKitGTK, which Hersir links.
        let (major, minor, micro) = unsafe {
            use webkit2gtk::ffi::{webkit_get_major_version, webkit_get_micro_version, webkit_get_minor_version};
            (webkit_get_major_version(), webkit_get_minor_version(), webkit_get_micro_version())
        };
        Some(format!("WebKitGTK {major}.{minor}.{micro}"))
    }
    #[cfg(not(target_os = "linux"))]
    None
}

/// Ends the main window's page process, if it still runs. Only for a Hersir that is about to exit: the window
/// shows nothing after it, and WebKit doesn't start a new one by itself.
pub fn end(app: &AppHandle) {
    #[cfg(target_os = "linux")]
    if let Some(w) = app.get_webview_window("main") {
        // On the main thread (setup and the event loop) this runs at once, not later.
        let _ = w.with_webview(|wv| {
            use webkit2gtk::WebViewExt;
            wv.inner().terminate_web_process();
        });
    }
    // macOS and Windows: their web views have no such crash; their page process ends with Hersir.
    #[cfg(not(target_os = "linux"))]
    let _ = app;
}
