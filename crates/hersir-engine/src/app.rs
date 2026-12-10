//! What the engine needs from the program it runs in (GA-440): `App`. Hersir's app implements it with its window, its
//! notifications and its exit, and a test fakes it.
//!
//! The rest of the engine doesn't know it: what changed goes through `AppState::notify` (`ui_notifier`), and a notification
//! and whether the window is out of sight through `AppState::desktop` (`desktop`). Both are made when the data opens for an
//! `App`; a test that has none (`test_state`, `open_state`) sets its own.
use std::sync::{Arc, OnceLock};

use gizai_core::db::Db;

use crate::notifications::{Desktop, Notice, Watch};
use crate::remote::{Remote, forward};
use crate::runs::Note;

/// The program the engine runs in. Every call may come from any thread, and none may keep it waiting.
pub trait App: Send + Sync + 'static {
    /// Something changed: the window hears it under the name and with the payload `Note::event` gives.
    fn tell(&self, note: Note);
    /// Shows a desktop notification.
    fn show(&self, notice: Notice);
    /// Whether the window is hidden, minimised or not focused ("The Chief answered" only notifies then).
    fn away(&self) -> bool;
    /// Asks the program to quit with this exit code, as a person would: it asks `quit::waits` before it ends.
    fn quit(&self, code: i32);
}

/// What `ui_notifier` looks at once the data is open: the Inbox's watch, and what says which computer the window shows. Not
/// the `AppState`: that holds the notifier, so the two would keep each other, and the data folder's lock, for good.
pub(crate) struct Opened {
    pub inbox: Arc<Watch>,
    pub remote: Arc<Remote>,
    pub db: Arc<Db>,
}

/// The one notifier (GA-344): everything that changes something tells the window through it, the Tauri commands
/// (`commands::changed`), the tools, runs and chats alike. What changed in the database is counted there too, whoever
/// wrote it (`Db::change_seq`). `opened` is set once the data is open.
pub(crate) fn ui_notifier(app: Arc<dyn App>, opened: Arc<OnceLock<Opened>>) -> Arc<dyn Fn(Note) + Send + Sync> {
    Arc::new(move |note| {
        // Tasks or chats changed: the desktop notifications look at the Inbox again. Not for your own change in the window.
        if matches!(note, Note::RowsChanged("tasks" | "chat_threads") | Note::ChatChanged)
            && let Some(o) = opened.get()
        {
            // as `notifications::poke`
            o.inbox.look();
        }
        // GA-373: while the window shows another computer, that computer's events take the place of this one's own
        if let Some(o) = opened.get()
            && forward::hides_on(&o.remote, &o.db, &note)
        {
            return;
        }
        app.tell(note);
    })
}

/// The app's notifications and window, as `AppState::desktop`.
pub(crate) fn desktop(app: &Arc<dyn App>) -> Desktop {
    let (shows, window) = (app.clone(), app.clone());
    Desktop { show: Arc::new(move |notice| shows.show(notice)), away: Arc::new(move || window.away()) }
}
