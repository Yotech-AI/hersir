//! The tokio runtime the engine's own work runs on (GA-440): the one it is given (`give`: the app gives Tauri's, so there is
//! one runtime in Hersir), else one it makes the first time it needs it (a test, a program without a window).
//!
//! Only for work that starts outside a runtime, or that must outlive the one it starts on: what runs on a runtime already
//! uses `tokio::spawn` there.
use std::future::Future;
use std::sync::OnceLock;

use tokio::runtime::{Handle, Runtime};
use tokio::task::JoinHandle;

enum On {
    Given(Handle),
    Own(Runtime),
}

static ON: OnceLock<On> = OnceLock::new();

/// The engine works on `handle`'s runtime from now on. Before anything else of the engine: once it has a runtime, that one
/// stays, and this answers false.
pub fn give(handle: Handle) -> bool {
    ON.set(On::Given(handle)).is_ok()
}

/// The engine's runtime: the one given, else its own, made now with a thread per CPU.
pub fn handle() -> &'static Handle {
    match ON.get_or_init(|| On::Own(Runtime::new().expect("the engine's runtime starts"))) {
        On::Given(handle) => handle,
        On::Own(runtime) => runtime.handle(),
    }
}

/// Runs `task` on the engine's runtime, from any thread.
pub fn spawn<F>(task: F) -> JoinHandle<F::Output>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    handle().spawn(task)
}

/// Runs `f` on a thread of the engine's runtime that may wait (for the database, a file, a process).
pub fn spawn_blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> JoinHandle<T> {
    handle().spawn_blocking(f)
}
