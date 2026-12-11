//! HT-3: this computer's own commands (`dispatch::HOST_ONLY`), called as Hersir's window calls them: the function
//! `generate_handler!` registers, with the app's own state (Tauri's mock app), its arguments by the names the window sends.
//! Only the window calls these now; the terminal app's list, which ran them for a test too, went with it. Every other
//! command runs as the allowlist runs it (`dispatch::run`), which is the same function. Shared by the tests beside it.
#![cfg(unix)] // the tests that use it run a fake CLI in a pseudo-terminal
use gizai_lib::remote::dispatch;
use gizai_lib::{chief_terminal, terminal};
use serde::Serialize;
use serde_json::Value;
use tauri::Manager;
use tauri::test::MockRuntime;

pub struct Window(tauri::App<MockRuntime>);

fn json<T: Serialize>(answer: Result<T, String>) -> Result<Value, String> {
    answer.map(|v| serde_json::to_value(v).unwrap())
}

impl Window {
    pub fn new(app: tauri::App<MockRuntime>) -> Window {
        Window(app)
    }

    /// `cmd` with `args`: its answer, or its sentence.
    pub async fn call(&self, cmd: &str, args: Value) -> Result<Value, String> {
        let app = self.0.handle();
        let text = |key: &str| args[key].as_str().map(str::to_string);
        let size = |key: &str| args[key].as_u64().unwrap() as u16;
        match cmd {
            "chief_terminal_open" => json(chief_terminal::chief_terminal_open(app.state(), size("cols"), size("rows"), text("runsOn"),
                                                                              args["fresh"].as_bool(), text("name")).await),
            "chief_terminal_thread" => json(chief_terminal::chief_terminal_thread(app.state(), text("name")).await),
            "chief_terminal_list" => json(chief_terminal::chief_terminal_list(app.state()).await),
            "terminal_list" => json(terminal::terminal_list(app.state()).await),
            "terminal_close" => json(terminal::terminal_close(app.state(), text("id").unwrap()).await),
            _ => dispatch::run(app.clone(), cmd, args).unwrap_or_else(|| panic!("{cmd}: add it here")).await,
        }
    }
}
