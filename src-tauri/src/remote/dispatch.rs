//! What a host runs for its devices (GA-373; research 3.12, 5.8): the allowlist. A device's call names one of this host's
//! own Tauri commands and its arguments, as the window's `invoke` sends them; the host runs it as if it was clicked here,
//! with every rule of the command in force, or refuses it with a sentence and a kind:
//!
//! - `unknown`: a command this Hersir doesn't know (a newer device): "Update Hersir on PC to do this from here.";
//! - `host_only`: a command that works on the host itself only (the terminal, the editor, folders, what widens what an
//!   agent may run, accounts, the updater, backups, the app and its window), or a field of the two forms that only the
//!   host may change: "The project's folder and setup commands can only be changed on PC.";
//! - `refused`: what this device may not do (*Board and chat only*: Run, Stop, Continue and approvals), a file path
//!   of the host's own, and a file over 100 MB;
//! - `failed`: the command ran and failed, with its own sentence.
//!
//! Every call is checked against the allowlist and the device's scope before its arguments are read (`check`). The
//! allowlist is one `remote_commands!` list (below): each command of 3.12's groups "as they are" and "need a change",
//! with its arguments, calling the same function as `lib.rs`'s `generate_handler!` with `app.state()` and `app.clone()`
//! (`run`). Every other command is on `HOST_ONLY`; a test lists every `#[tauri::command]` and fails on one that is on
//! neither list. The writes a device made are kept for 30 days in `remote_log` (`remote_device_log` lists them).
//!
//! GA-374: files. A device names files in `add_files`, `check_files` and `send_chat` by the `remote:` paths of its
//! uploads (`files`), which the host reads from its uploads folder; `open_file` and `screenshot_bytes` are answered with
//! the file as a blob (`files::file_out`, sent by `files::reply`). The session's own commands, beyond the window's
//! (`SESSION`): `remote_directory` (the host's projects, research 3.11), `remote_take_upload`, `remote_file` and
//! `remote_push_set` (GA-399: the calling device's pushes on or off).
//!
//! GA-404: the terminal app (contract C1, `client`) is a caller on this computer, "Terminal" with scope "full": it may call
//! every command of `ALLOWED` and of `LOCAL`, the second list here, which holds the commands of `HOST_ONLY` a person at
//! this computer uses (`check_terminal`, `terminal_handler`). A device still gets `host_only` for each of them. The
//! terminal's writes go in `remote_log` under `TERMINAL_ID`, as a device's do.
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use gizai_core::model::*;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use tauri::{AppHandle, Manager, Runtime};

use super::{Caller, Handler, now, unknown_command};
use crate::AppState;
use crate::runs;

/// How long a device's writes are kept in `remote_log`.
pub const LOG_DAYS: i64 = 30;
/// How many of a device's writes `remote_device_log` gives, newest first.
pub const LOG_SHOWN: usize = 50;

/// A command's answer, or its own error sentence.
pub type Answer = Result<Value, String>;
/// A command on its way (`run`).
pub type Running = Pin<Box<dyn Future<Output = Answer> + Send>>;
/// What runs an allowed command: in the app `tauri_runner` (the commands themselves); a test may give its own.
pub type Runner = Arc<dyn Fn(&AppState, &str, Value) -> Answer + Send + Sync>;

// ---- the sentences ----

/// A command that works on the host itself only.
pub fn host_only(host: &str) -> String {
    format!("This can only be done on {host} itself.")
}

/// *Board and chat only*: Run, Stop, Continue and approvals.
pub fn board_only(device: &str, host: &str) -> String {
    format!("{host} lets {device} use its board and chat only: no Run, Stop, Continue or approvals.")
}

/// A project's folder, its setup and preview commands (word for word: research 5.8's refusals).
pub fn project_folder(host: &str) -> String {
    format!("The project's folder and setup commands can only be changed on {host}.")
}

/// A project's *Chief may merge*.
pub fn project_merge(host: &str) -> String {
    format!("Whether the Chief may merge can only be changed on {host}.")
}

/// Settings: the programs Hersir starts (Claude Code, gh).
pub fn settings_programs(host: &str) -> String {
    format!("The programs Hersir starts can only be changed on {host}.")
}

/// Settings: the data folder.
pub fn settings_data(host: &str) -> String {
    format!("The data folder can only be changed on {host}.")
}

/// Settings: the Editor's folders.
pub fn settings_editor(host: &str) -> String {
    format!("The Editor's folders can only be changed on {host}.")
}

/// Settings: how pushes reach GitHub.
pub fn settings_push(host: &str) -> String {
    format!("How pushes reach GitHub can only be changed on {host}.")
}

/// Settings: the preview ports.
pub fn settings_ports(host: &str) -> String {
    format!("The preview ports can only be changed on {host}.")
}

/// Settings: memory and CPU for agent runs.
pub fn settings_limits(host: &str) -> String {
    format!("Memory and CPU for agent runs can only be changed on {host}.")
}

/// A file path of the host's own, from a device (research 3.12, *Files in*): a device uploads its files first.
pub const UPLOAD_FIRST: &str = "Files from another device must be uploaded.";

/// A file of the host's that couldn't be sent to a device (research 3.12, *Files out*).
pub fn files_out(host: &str) -> String {
    format!("That file on {host} can't be sent to another device.")
}

/// An answer too large even for a blob (64 MiB; GA-374 sends answers over 1 MiB as blobs).
pub fn too_large(host: &str) -> String {
    format!("{host}'s answer is too large to send to this device.")
}

/// The session's own commands a device may call beyond the window's (PROTOCOL.md, *The session*), with any scope:
/// `remote_directory` (the host's name and projects, no data), `remote_take_upload` (a file the device uploaded),
/// `remote_file` (a file of the host's, as a blob) and `remote_push_set` (pushes on or off for the calling device,
/// GA-399). They aren't the window's commands, so neither list has them.
pub const SESSION: &[&str] = &["remote_directory", "remote_take_upload", "remote_file", "remote_push_set"];

// ---- the allowlist ----

/// Turns a command's own answer into JSON, as the window gets it.
fn json_of<T: tauri::ipc::IpcResponse>(r: Result<T, String>) -> Answer {
    match r?.body().map_err(|e| e.to_string())? {
        tauri::ipc::InvokeResponseBody::Json(s) => serde_json::from_str(&s).map_err(|e| e.to_string()),
        // a file's bytes (`screenshot_bytes`): GA-374 sends those as a blob
        tauri::ipc::InvokeResponseBody::Raw(_) => Err("This answer is a file, which needs a blob.".into()),
    }
}

/// An argument as Tauri reads it for the command: its key in camelCase; a missing key is null, which only an `Option`
/// takes.
fn arg<T: DeserializeOwned>(cmd: &str, args: &Value, name: &str) -> Result<T, String> {
    let key = camel(name);
    match args.get(&key) {
        Some(v) => T::deserialize(v).map_err(|e| format!("invalid args `{key}` for command `{cmd}`: {e}")),
        None => T::deserialize(&Value::Null).map_err(|_| format!("command {cmd} missing required key {key}")),
    }
}

/// `task_id` → `taskId`, as Tauri names a command's arguments for the window.
pub fn camel(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut up = false;
    for c in name.chars() {
        if c == '_' {
            up = true;
        } else if up {
            out.extend(c.to_uppercase());
            up = false;
        } else {
            out.push(c);
        }
    }
    out
}

/// A command's leading arguments, as `generate_handler!` gives them: the app (`app.clone()`) and the state
/// (`app.state()`).
macro_rules! lead {
    (app, $app:ident) => {
        $app.clone()
    };
    (st, $app:ident) => {
        $app.state::<AppState>()
    };
}

/// A command's answer as JSON: most commands are async and answer `Result<T, String>`, a few (`plain`) their value; a
/// few of `LOCAL` aren't async (`sync`: `Result<T, String>`; `sync_plain`: their value).
macro_rules! answer {
    (plain; $e:expr) => {
        json_of(Ok::<_, String>($e.await))
    };
    (sync; $e:expr) => {
        json_of($e)
    };
    (sync_plain; $e:expr) => {
        json_of(Ok::<_, String>($e))
    };
    (; $e:expr) => {
        json_of($e.await)
    };
}

/// What a write is about, for `remote_log` (`Target`).
macro_rules! target {
    () => {
        None
    };
    ($kind:ident ( $key:ident )) => {
        Some(Target::$kind(stringify!($key)))
    };
}

/// Whether a command writes (`write`) or only reads (`read`).
macro_rules! writes {
    (write) => {
        true
    };
    (read) => {
        false
    };
}

/// A list of commands, each as `read|write name = path [leading arguments] (arguments) plain|sync|sync_plain? @ target?;`,
/// after the names on the list that aren't run from it (`[…]`). It makes the list, whether each writes, what each write
/// is about and the function that runs them (`remote_commands!`: `ALLOWED`, `writes`, `target_of` and `run`;
/// `local_commands!`: `LOCAL`, `local_writes`, `local_target_of` and `run_local`).
macro_rules! command_list {
    (#[doc = $list_doc:literal] $list:ident [ $($extra:ident),* ], $writes:ident, $target_of:ident, $run:ident;
     $( $kind:ident $name:ident = $($path:ident)::+ [ $($lead:ident)* ] ( $($arg:ident : $ty:ty),* ) $($how:ident)?
        $(@ $target:ident ( $tkey:ident ))? ; )*) => {
        #[doc = $list_doc]
        pub const $list: &[&str] = &[$(stringify!($extra),)* $(stringify!($name)),*];

        /// Whether a command of the list writes: a device's writes, and the terminal's, go in `remote_log`.
        pub fn $writes(cmd: &str) -> bool {
            match cmd {
                $(stringify!($name) => writes!($kind),)*
                _ => false,
            }
        }

        /// What a write of the list is about: a card, a run's card, a chat, a project.
        fn $target_of(cmd: &str) -> Option<Target> {
            match cmd {
                $(stringify!($name) => target!($($target($tkey))?),)*
                _ => None,
            }
        }

        /// A command of the list, run as `generate_handler!` runs it: its arguments read from `args` by name, then the
        /// same function with `app.state()` and `app.clone()`. None for a command not on the list. Any runtime: the
        /// app's, or a test's mock one (`tauri::test`).
        pub fn $run<Rt: Runtime>(app: AppHandle<Rt>, cmd: &str, args: Value) -> Option<Running> {
            match cmd {
                $(stringify!($name) => Some(Box::pin(async move {
                    $(let $arg: $ty = arg(stringify!($name), &args, stringify!($arg))?;)*
                    let _ = &args;
                    let app = &app;
                    let _ = app;
                    answer!($($how)?; crate::$($path)::+($(lead!($lead, app),)* $($arg),*))
                })),)*
                _ => None,
            }
        }
    };
}

/// The allowlist: each command as `read|write name = path [leading arguments] (arguments) plain? @ target?;`. It makes
/// `ALLOWED`, `writes`, `target_of` and `run`.
macro_rules! remote_commands {
    ($($entry:tt)*) => {
        command_list! {
            #[doc = "Every command a device may call, as 3.12 groups them (\"as they are\" and \"need a change\")."]
            ALLOWED [], writes, target_of, run;
            $($entry)*
        }
    };
}

/// GA-404: `LOCAL`, the commands of `HOST_ONLY` a client on this computer may call (the terminal app, contract C1), as
/// `remote_commands!` lists the allowlist: first `by the connection:` the commands the client API answers itself, then
/// each command as `read|write name = path [leading arguments] (arguments) plain|sync|sync_plain? @ target?;`. It makes
/// `LOCAL`, `local_writes`, `local_target_of` and `run_local`.
macro_rules! local_commands {
    (by the connection: $($own:ident),* ; $($entry:tt)*) => {
        command_list! {
            #[doc = "GA-404: the commands of `HOST_ONLY` a person at this computer uses, which the terminal app may call \
                (contract C1) beside `ALLOWED`: every one but the Editor and cards by hand, the Docs page's server, the \
                other computers this one shows, the window's own and the onboarding's end. A Remote device still gets \
                `host_only` for each of them (`check`)."]
            LOCAL [$($own),*], local_writes, local_target_of, run_local;
            $($entry)*
        }
    };
}

remote_commands! {
    // Clients, contacts, people (as they are)
    read list_clients = commands::list_clients [st] ();
    read get_client = commands::get_client [st] (id: String);
    write save_client = commands::save_client [app st] (id: Option<String>, input: ClientInput);
    write archive_client = commands::archive_client [app st] (id: String);
    read list_contacts = commands::list_contacts [st] (client_id: String);
    write save_contact = commands::save_contact [app st] (contact: Contact);
    write remove_contact = commands::remove_contact [app st] (id: String);
    read list_users = commands::list_users [st] ();
    write add_user = commands::add_user [app st] (name: String, email: Option<String>);
    // Projects (as they are; `save_project` below)
    read list_projects = commands::list_projects [st] ();
    read get_project = commands::get_project [st] (id: String);
    read project_team_move = commands::project_team_move [st] (id: String, team_id: String);
    read project_time = commands::project_time [st] (id: String, since: Option<i64>, until: Option<i64>);
    // Cards (as they are)
    read list_tasks = commands::list_tasks [st] (filter: TaskFilter);
    read get_task = commands::get_task [st] (id: String);
    write create_task = commands::create_task [app st] (input: TaskInput) @ NewTask(input);
    write update_task = commands::update_task [app st] (id: String, patch: TaskPatch) @ Task(id);
    write move_task = commands::move_task [app st] (id: String, state_id: String, sort_key: String) @ Task(id);
    write set_task_labels = commands::set_task_labels [app st] (id: String, label_ids: Vec<String>) @ Task(id);
    read get_builds_on = commands::get_builds_on [st] (id: String);
    write add_builds_on = commands::add_builds_on [app st] (id: String, on: String) @ Task(id);
    write remove_builds_on = commands::remove_builds_on [app st] (id: String, on: String) @ Task(id);
    read list_archived_tasks = commands::list_archived_tasks [st] (project_id: Option<String>);
    write archive_task = commands::archive_task [app st] (id: String) @ Task(id);
    write restore_task = commands::restore_task [app st] (id: String) @ Task(id);
    write move_tasks = commands::move_tasks [app st] (ids: Vec<String>, state_id: String) @ Tasks(ids);
    write archive_tasks = commands::archive_tasks [app st] (ids: Vec<String>) @ Tasks(ids);
    write restore_tasks = commands::restore_tasks [app st] (ids: Vec<String>) @ Tasks(ids);
    read task_activity = commands::task_activity [st] (task_id: String);
    read list_comments = commands::list_comments [st] (task_id: String);
    write add_comment = commands::add_comment [app st] (task_id: String, body_md: String) @ Task(task_id);
    read item_id = commands::item_id [st] (kind: String, key: String);
    read suggest_agent = commands::suggest_agent [st] (task_id: String);
    read card_changes = changes::card_changes [st] (task_id: String);
    read card_file_diff = changes::card_file_diff [st] (task_id: String, path: String, old_path: Option<String>, from: String, to: Option<String>);
    read run_changes = changes::run_changes [st] (run_id: String);
    read list_screenshots = screenshots::list_screenshots [st] (task_id: String);
    // Teams, columns, labels (as they are: an agent on a column starts runs within its own rights)
    read list_teams = commands::list_teams [st] ();
    read get_team = commands::get_team [st] (id: Option<String>);
    write add_team = commands::add_team [app st] (name: String);
    write rename_state = commands::rename_state [app st] (state_id: String, name: String);
    write add_state = commands::add_state [app st] (team_id: String, name: String, after_id: String, category: String);
    write set_column = commands::set_column [app st] (state_id: String, input: gizai_core::columns::ColumnInput);
    write add_column_agent = commands::add_column_agent [app st] (state_id: String, agent_id: String);
    write remove_column_agent = commands::remove_column_agent [app st] (state_id: String, agent_id: String);
    read column_removal = commands::column_removal [st] (state_id: String);
    write remove_state = commands::remove_state [app st] (state_id: String, target_id: String);
    read list_labels = commands::list_labels [st] ();
    write save_label = commands::save_label [app st] (id: Option<String>, name: String, color: Option<String>);
    write remove_label = commands::remove_label [app st] (id: String);
    write add_branch = commands::add_branch [app st] (team_id: String, name: String);
    write remove_branch = commands::remove_branch [app st] (team_id: String, key: String);
    // Docs and Memory (as they are), and the Docs page's reads of a project's docs and commits
    read list_docs = commands::list_docs [st] (project_id: String);
    read get_doc = commands::get_doc [st] (id: String);
    write create_doc = commands::create_doc [app st] (project_id: String, title: String);
    write save_doc = commands::save_doc [app st] (id: String, body_md: String, base_version: i64);
    write rename_doc = commands::rename_doc [app st] (id: String, title: String);
    read doc_versions = commands::doc_versions [st] (id: String);
    read doc_version_body = commands::doc_version_body [st] (id: String, version: i64);
    read agent_notes = commands::agent_notes [app st] (agent_id: String);
    read memory_notes = commands::memory_notes [st] (text: bool);
    write memory_create = commands::memory_create [app st] (path: String, body_md: String);
    write memory_move = commands::memory_move [app st] (id: String, to: String);
    read memory_search = commands::memory_search [st] (query: String, limit: Option<usize>);
    read memory_recent = commands::memory_recent [st] (limit: Option<usize>);
    read memory_enabled = commands::memory_enabled [st] ();
    write set_memory_enabled = commands::set_memory_enabled [app st] (on: bool);
    read ask_lead_enabled = commands::ask_lead_enabled [st] ();
    write set_ask_lead_enabled = commands::set_ask_lead_enabled [app st] (on: bool);
    read docs_index = devdocs::docs_index [st] (project_id: String);
    read docs_source = devdocs::docs_source [st] (project_id: String, path: String);
    read docs_commit = devdocs::docs_commit [st] (project_id: String, hash: String);
    // Runs (as they are; not for a device with *Board and chat only*, `BOARD_REFUSED`)
    write start_run = commands::start_run [st] (task_id: String, agent_id: Option<String>) @ Task(task_id);
    write stop_run = commands::stop_run [st] (run_id: String) @ Run(run_id);
    write continue_run = commands::continue_run [st] (run_id: String, note: Option<String>) @ Run(run_id);
    write continue_after_run_for_me = commands::continue_after_run_for_me [st] (task_id: String) @ Task(task_id);
    read list_runs = commands::list_runs [st] (task_id: String);
    read run_events = commands::run_events [st] (run_id: String, after_seq: Option<u64>);
    read run_commits = commands::run_commits [st] (run_id: String);
    read live_runs = commands::live_runs [st] ();
    // Pull requests and git hosts (as they are: the push and the pull request are the host's, with its gh or token)
    write open_pull_request = commands::open_pull_request [st] (task_id: String) @ Task(task_id);
    read check_pull_request = commands::check_pull_request [st] (task_id: String);
    read github_status = commands::github_status [st] ();
    read github_check = commands::github_check [st] ();
    read bitbucket_status = commands::bitbucket_status [st] ();
    read bitbucket_check = commands::bitbucket_check [st] ();
    // The Chief's chat and approvals (as they are; approvals not for *Board and chat only*; `send_chat` below)
    read list_chat_threads = commands::list_chat_threads [st] (limit: Option<usize>);
    read get_chat_thread = commands::get_chat_thread [st] (thread_id: String);
    read main_chat = commands::main_chat [st] ();
    read waiting_items = commands::waiting_items [st] ();
    write dismiss_item = commands::dismiss_item [st] (id: String) @ Item(id);
    read pinned_chats = commands::pinned_chats [st] ();
    write pin_chat = commands::pin_chat [app st] (thread_id: String) @ Chat(thread_id);
    write unpin_chat = commands::unpin_chat [app st] (thread_id: String) @ Chat(thread_id);
    write rename_chat = commands::rename_chat [app st] (thread_id: String, title: String) @ Chat(thread_id);
    read search_chat_threads = commands::search_chat_threads [st] (query: String);
    read chat_messages = commands::chat_messages [st] (thread_id: String);
    read chat_messages_page = commands::chat_messages_page [st] (thread_id: String, limit: Option<usize>, before: Option<String>, after: Option<String>);
    read chat_queue = commands::chat_queue [st] (thread_id: String);
    write edit_queued_chat = commands::edit_queued_chat [st] (id: String, text: String) @ Queued(id);
    write remove_queued_chat = commands::remove_queued_chat [st] (id: String) @ Queued(id);
    write send_chat_queue = commands::send_chat_queue [st] (thread_id: String) @ Chat(thread_id);
    write set_chat_cli = commands::set_chat_cli [st] (thread_id: String, cli: Option<String>) @ Chat(thread_id);
    write answer_chat_on = commands::answer_chat_on [st] (thread_id: String, cli: String, note_id: String) @ Chat(thread_id);
    read chat_clis = commands::chat_clis [st] ();
    write stop_chat = commands::stop_chat [st] (thread_id: String) @ Chat(thread_id);
    read chat_live = commands::chat_live [st] ();
    read chat_agent = commands::chat_agent [st] ();
    write dismiss_chat = commands::dismiss_chat [app st] (thread_id: String) @ Chat(thread_id);
    read pending_actions = commands::pending_actions [st] (thread_id: String);
    write approve_pending_action = commands::approve_pending_action [st] (id: String) @ Pending(id);
    write approve_pending_actions = commands::approve_pending_actions [st] (ids: Vec<String>) @ Pendings(ids);
    write discard_pending_action = commands::discard_pending_action [st] (id: String) @ Pending(id);
    // Agents: reads, and pausing (as they are: pausing narrows)
    read get_agent = commands::get_agent [st] (id: String);
    read agent_stats = commands::agent_stats [st] (id: String, days: i64);
    read agent_runs = commands::agent_runs [st] (id: String, limit: i64);
    read agent_next_task = commands::agent_next_task [st] (id: String);
    write set_agent_status = commands::set_agent_status [app st] (actor_id: String, status: String);
    read list_clis = commands::list_clis [st] ();
    read claude_models = commands::claude_models [st] (refresh: bool, cli: Option<String>);
    read role_template = commands::role_template [] (role: String) plain;
    read role_tools = commands::role_tools [] (role: String) plain;
    read agent_mcp = commands::agent_mcp [st] (agent_id: String);
    read agent_cli_tools = commands::agent_cli_tools [st] (agent_id: Option<String>, cli_id: String);
    read list_mcp_servers = commands::list_mcp_servers [st] ();
    read browser_entry = commands::browser_entry [st] ();
    // Usage and status (as they are), and Hersir Cloud's status for Settings → Hersir Cloud, read-only on a device; you
    // on this host (GA-374: the window's views for you use the shown host's own person)
    read you_id = commands::you_id [st] ();
    read usage_summary = commands::usage_summary [st] (period: String);
    read subscription_limits = commands::subscription_limits [st] ();
    read get_settings = commands::get_settings [st] ();
    read backup_status = commands::backup_status [st] ();
    write back_up_now = commands::back_up_now [st] ();
    read update_status = commands::update_status [st] ();
    read get_logs_info = logs::get_logs_info [st] ();
    read app_info = app_info [st] ();
    read restore_status = commands::restore_status [st] ();
    read cloud_status = cloud::cloud_status [st] ();
    // Files: list and remove (as they are)
    read list_files = commands::list_files [st] (owner_type: String, owner_id: String);
    write remove_file = commands::remove_file [app st] (id: String);
    // Files in (need a change: only `remote:` uploads, GA-374; `check` and `files::resolve`)
    write add_files = commands::add_files [app st] (owner_type: String, owner_id: String, paths: Vec<String>);
    write send_chat = commands::send_chat [st] (thread_id: Option<String>, text: String, cli: Option<String>, files: Option<Vec<String>>, answers_item: Option<String>) @ Chat(thread_id);
    read check_files = commands::check_files [] (paths: Vec<String>);
    read paste_clipboard_image = pasted::paste_clipboard_image [app st] ();
    // Files out (need a change: the file as a blob, GA-374; `files::file_out`)
    read open_file = commands::open_file [app st] (id: String);
    read screenshot_bytes = screenshots::screenshot_bytes [st] (file_id: String);
    // The two forms (need a change: the fields only the host may change are refused, `check`)
    write save_project = commands::save_project [app st] (id: Option<String>, input: ProjectInput) @ Project(id);
    write save_settings = commands::save_settings [app st] (settings: runs::Settings);
}

/// The commands that work on the host itself only (research 3.12), and this computer's own: a device's call to one is
/// refused with `host_only`.
pub const HOST_ONLY: &[&str] = &[
    // the terminal, and the Chief in one (GA-407, contract C2; GA-431: its sessions)
    "terminal_list", "terminal_open", "terminal_attach", "terminal_input", "terminal_resize", "terminal_ack",
    "terminal_rename", "terminal_close", "chief_terminal_open", "chief_terminal_thread", "chief_terminal_list",
    // the Editor and cards by hand: they work in the host's folders
    "editor_folders", "editor_list", "editor_read", "editor_write", "editor_create", "editor_rename", "editor_delete",
    "editor_files", "editor_search", "editor_git", "editor_versions", "editor_apps", "open_in_app", "editor_main",
    "editor_fetch", "editor_update", "start_by_hand", "hand_card", "hand_commit", "hand_push", "hand_over",
    // folders and worktrees
    "check_repo", "check_agent_folders", "list_old_worktrees", "remove_old_worktrees", "remove_old_worktree_anyway",
    "open_logs_folder", "scan_projects_folder", "projects_folder_guess",
    // what widens what an agent may run
    "add_agent", "update_agent", "save_agent_mcp", "save_agent_cli_tools", "ask_cli_tools", "save_clis", "find_clis",
    "detect_claude", "detect_gh", "save_mcp_server", "remove_mcp_server", "list_mcp_tools", "scan_claude_code_mcp",
    "import_mcp_servers", "mcp_sign_in", "mcp_sign_out", "save_browser_entry", "list_browser_tools", "check_team_export",
    "save_team_template", "team_templates", "preview_team_template", "import_team_template",
    // Claude Desktop on the host (GA-338)
    "claude_desktop_status", "claude_desktop_connect", "claude_desktop_disconnect",
    // the keychain and accounts
    "github_login", "github_login_wait", "github_login_cancel", "bitbucket_save_login", "bitbucket_remove_login",
    // the updater
    "check_for_updates", "set_update_auto_check", "start_update", "stop_update", "restart_gizai",
    // backups and restore
    "save_backup_settings", "list_backups", "start_restore", "cancel_restore", "restart_to_restore",
    "dismiss_restore_result",
    // Hersir Cloud: the host's sign-in, its key, Cloud Backup, its computers and its name (GA-386: each computer is
    // renamed on itself)
    "cloud_sign_in", "cloud_cancel_sign_in", "cloud_sign_out", "cloud_make_key", "cloud_confirm_recovery",
    "cloud_enter_recovery", "cloud_new_recovery", "cloud_save_settings", "cloud_back_up_now", "cloud_list_backups",
    "cloud_start_restore", "cloud_computers", "cloud_remove_computer", "cloud_open_account", "cloud_set_name",
    // Use from other devices: this computer's own devices and hosts
    "remote_status", "remote_set", "remote_pair_start", "remote_pair_answer", "remote_pair_cancel",
    "remote_remove_device", "remote_disconnect_all", "remote_device_log", "hosts", "host_pair", "host_select",
    "host_check_again", "host_notify_when_back", "repo_elsewhere",
    // the Docs page's server on the host's own address (127.0.0.1)
    "docs_serve",
    // the app and its window
    "exit_app", "selftest_report", "selftest_panic", "selftest_paste", "tour_still", "tour_steps", "set_unsaved_edits",
    "close_answer", "glass_support", "onboarding_pending", "finish_onboarding", "skip_onboarding",
    "dismiss_unexpected_end",
    // the terminal app's key (GA-404): this computer's own, never a device's
    "terminal_client_status", "terminal_client_new_key",
];

local_commands! {
    // a terminal's output: the client API's own `attach` (`client`), as the window's Channel can't cross the socket
    by the connection: terminal_attach;
    // the terminal (`terminal_input`, `terminal_resize` and `terminal_ack` run in the order they come: `client`)
    read terminal_list = terminal::terminal_list [st] ();
    write terminal_open = terminal::terminal_open [st] (folder: String, cols: u16, rows: u16, name: Option<String>);
    read terminal_input = terminal::terminal_input [st] (id: String, data: String, binary: bool) sync;
    read terminal_resize = terminal::terminal_resize [st] (id: String, cols: u16, rows: u16) sync;
    read terminal_ack = terminal::terminal_ack [st] (id: String, bytes: u32) sync;
    write terminal_rename = terminal::terminal_rename [st] (id: String, name: String);
    write terminal_close = terminal::terminal_close [st] (id: String);
    // the Chief in a terminal (GA-407, contract C2): its CLI in a terminal named Chief, and its chat; GA-431: each session
    // by its name (`name`: null, missing or "" is the default), and the ones that run
    write chief_terminal_open = chief_terminal::chief_terminal_open [st] (cols: u16, rows: u16, runs_on: Option<String>, fresh: Option<bool>, name: Option<String>);
    read chief_terminal_thread = chief_terminal::chief_terminal_thread [st] (name: Option<String>);
    read chief_terminal_list = chief_terminal::chief_terminal_list [st] ();
    // folders and worktrees
    read check_repo = commands::check_repo [] (path: String);
    read check_agent_folders = commands::check_agent_folders [st] (folders: Vec<gizai_core::folders::Folder>);
    read list_old_worktrees = commands::list_old_worktrees [st] ();
    write remove_old_worktrees = commands::remove_old_worktrees [st] (task_ids: Vec<String>) @ Tasks(task_ids);
    write remove_old_worktree_anyway = commands::remove_old_worktree_anyway [st] (task_id: String) @ Task(task_id);
    read open_logs_folder = logs::open_logs_folder [app st] ();
    read scan_projects_folder = commands::scan_projects_folder [st] (folder: String);
    read projects_folder_guess = commands::projects_folder_guess [st] ();
    // what widens what an agent may run
    write add_agent = commands::add_agent [app st] (team_id: String, input: AgentInput);
    write update_agent = commands::update_agent [app st] (actor_id: String, input: AgentInput);
    write save_agent_mcp = commands::save_agent_mcp [app st] (agent_id: String, tools: gizai_core::mcp_servers::AgentTools);
    write save_agent_cli_tools = commands::save_agent_cli_tools [app st] (agent_id: String, tools: crate::mcp_servers::CliToolsInput);
    read ask_cli_tools = commands::ask_cli_tools [st] (cli_id: String);
    write save_clis = commands::save_clis [app st] (clis: Vec<gizai_core::clis::Cli>);
    read find_clis = commands::find_clis [st] ();
    read detect_claude = commands::detect_claude [st] ();
    read detect_gh = commands::detect_gh [st] ();
    write save_mcp_server = commands::save_mcp_server [app st] (input: crate::mcp_servers::ServerInput);
    write remove_mcp_server = commands::remove_mcp_server [app st] (id: String);
    read list_mcp_tools = commands::list_mcp_tools [app st] (id: String);
    read scan_claude_code_mcp = commands::scan_claude_code_mcp [st] ();
    write import_mcp_servers = commands::import_mcp_servers [app st] (picks: Vec<crate::mcp_servers::Pick>);
    write mcp_sign_in = commands::mcp_sign_in [app st] (id: String);
    write mcp_sign_out = commands::mcp_sign_out [app st] (id: String);
    write save_browser_entry = commands::save_browser_entry [app st] (entry: gizai_core::mcp_servers::BrowserEntry);
    read list_browser_tools = commands::list_browser_tools [app st] ();
    read check_team_export = commands::check_team_export [st] (team_id: String);
    write save_team_template = commands::save_team_template [st] (team_id: String, path: String);
    read team_templates = commands::team_templates [] () plain;
    read preview_team_template = commands::preview_team_template [st] (source: gizai_core::templates::Source);
    write import_team_template = commands::import_team_template [app st] (source: gizai_core::templates::Source, name: String);
    // Claude Desktop on this computer (GA-338)
    read claude_desktop_status = commands::claude_desktop_status [st] ();
    write claude_desktop_connect = commands::claude_desktop_connect [app st] (add_to_config: bool);
    write claude_desktop_disconnect = commands::claude_desktop_disconnect [app st] ();
    // the keychain and accounts
    write github_login = commands::github_login [st] ();
    read github_login_wait = commands::github_login_wait [st] ();
    write github_login_cancel = commands::github_login_cancel [st] ();
    write bitbucket_save_login = commands::bitbucket_save_login [st] (email: String, token: String);
    write bitbucket_remove_login = commands::bitbucket_remove_login [st] ();
    // the updater
    read check_for_updates = commands::check_for_updates [st] ();
    write set_update_auto_check = commands::set_update_auto_check [st] (on: bool);
    write start_update = commands::start_update [st] (version: String);
    write stop_update = commands::stop_update [st] ();
    write restart_gizai = commands::restart_gizai [app st] ();
    // backups and restore
    write save_backup_settings = commands::save_backup_settings [st] (settings: gizai_core::backups::BackupSettings);
    read list_backups = commands::list_backups [st] (folder: Option<String>);
    write start_restore = commands::start_restore [st] (folder: String, name: String);
    write cancel_restore = commands::cancel_restore [st] ();
    write restart_to_restore = commands::restart_to_restore_on [app st] ();
    write dismiss_restore_result = commands::dismiss_restore_result [st] ();
    // Hersir Cloud: this computer's sign-in, its key, Cloud Backup, its computers and its name
    write cloud_sign_in = cloud::cloud_sign_in [app st] ();
    write cloud_cancel_sign_in = cloud::cloud_cancel_sign_in [st] ();
    write cloud_sign_out = cloud::cloud_sign_out [st] ();
    write cloud_make_key = cloud::cloud_make_key [st] ();
    write cloud_confirm_recovery = cloud::cloud_confirm_recovery [st] (last_group: String);
    write cloud_enter_recovery = cloud::cloud_enter_recovery [st] (code: String);
    write cloud_new_recovery = cloud::cloud_new_recovery [st] ();
    write cloud_save_settings = cloud::cloud_save_settings [st] (s: crate::cloud::SettingsChange);
    write cloud_back_up_now = cloud::cloud_back_up_now [st] ();
    read cloud_list_backups = cloud::cloud_list_backups [st] ();
    write cloud_start_restore = cloud::cloud_start_restore [st] (name: String);
    read cloud_computers = cloud::cloud_computers [st] ();
    write cloud_remove_computer = cloud::cloud_remove_computer [st] (id: String, lost: bool);
    read cloud_open_account = cloud::cloud_open_account [app st] ();
    write cloud_set_name = cloud::cloud_set_name [st] (name: String);
    // Use from other devices: this computer's own devices (not the hosts it shows: those are the window's)
    read remote_status = remote::remote_status [st] ();
    write remote_set = remote::remote_set [st] (s: super::RemoteChange);
    write remote_pair_start = remote::remote_pair_start [st] ();
    write remote_pair_answer = remote::remote_pair_answer [st] (pairing_id: String, add: bool, scope: String);
    write remote_pair_cancel = remote::remote_pair_cancel [st] (pairing_id: String);
    write remote_remove_device = remote::remote_remove_device [st] (id: String);
    write remote_disconnect_all = remote::remote_disconnect_all [st] ();
    read remote_device_log = remote::remote_device_log [st] (id: String);
    // the app: Quit Hersir completely, and whether the onboarding waits
    write exit_app = exit_app_from_terminal [app] (code: i32) sync_plain;
    read onboarding_pending = commands::onboarding_pending [st] ();
    // the terminal app's key (GA-404): its fingerprint and times, and a new one; never the key itself
    read terminal_client_status = terminal_client::terminal_client_status [st] ();
    write terminal_client_new_key = terminal_client::terminal_client_new_key [st] ();
}

/// What a device with *Board and chat only* may not do: Run, Stop, Continue and approvals.
pub const BOARD_REFUSED: &[&str] = &[
    "start_run", "stop_run", "continue_run", "continue_after_run_for_me", "approve_pending_action",
    "approve_pending_actions", "discard_pending_action",
];

// ---- the check ----

/// A refusal: its sentence and kind.
fn no(message: String, kind: &str) -> Result<(), (String, String)> {
    Err((message, kind.to_string()))
}

/// Whether this host runs `cmd` for `caller`: first the command against the allowlist and the device's scope, before
/// any argument is read; then, for the two forms, each field only the host may change, and the file paths of the host's
/// own. A refusal is its sentence and kind.
pub fn check(st: &AppState, caller: &Caller, cmd: &str, args: &Value) -> Result<(), (String, String)> {
    let host = crate::cloud::computer_name(st);
    // the session's own commands: every device may (a *Board and chat only* one adds files to cards and chats too)
    if SESSION.contains(&cmd) {
        return Ok(());
    }
    if !ALLOWED.contains(&cmd) {
        return if HOST_ONLY.contains(&cmd) { no(host_only(&host), "host_only") } else { no(unknown_command(&host), "unknown") };
    }
    // anything but "full" is the narrower scope
    if caller.scope != "full" && BOARD_REFUSED.contains(&cmd) {
        return no(board_only(&caller.name, &host), "refused");
    }
    match cmd {
        "save_project" => project_fields(st, &host, args),
        "save_settings" => settings_fields(st, &host, args),
        "send_chat" => paths_in(args, "files"),
        "add_files" | "check_files" => paths_in(args, "paths"),
        // it would read the host's own clipboard: a device pastes its own image and uploads it
        "paste_clipboard_image" => no(UPLOAD_FIRST.into(), "refused"),
        _ => Ok(()),
    }
}

/// File paths from a device: only its uploads (`remote:<upload id>/<name>`, GA-374), never a path on the host.
fn paths_in(args: &Value, key: &str) -> Result<(), (String, String)> {
    let Some(list) = args.get(key).and_then(Value::as_array) else { return Ok(()) };
    if list.iter().all(|p| p.as_str().is_some_and(super::files::is_token)) { Ok(()) } else { no(UPLOAD_FIRST.into(), "refused") }
}

/// Text as a project or setting keeps it: trimmed, and empty as none.
fn cleaned(s: Option<&str>) -> Option<String> {
    s.map(str::trim).filter(|s| !s.is_empty()).map(String::from)
}

/// `save_project` from a device: its folder, setup and preview commands and *Chief may merge* stay as they are on the
/// host (research 3.12: they run programs on the host, or are set only by a person, in the app); every other field
/// works. A new project gets them as a new project would.
fn project_fields(st: &AppState, host: &str, args: &Value) -> Result<(), (String, String)> {
    let Some(input) = args.get("input").and_then(|v| serde_json::from_value::<ProjectInput>(v.clone()).ok()) else {
        // the command refuses it with its own sentence
        return Ok(());
    };
    let id = args.get("id").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
    let copy = |list: &Vec<String>| gizai_core::projects::clean_copy_paths(list).ok();
    let folder_changed = match id {
        Some(id) => {
            let Ok(p) = gizai_core::projects::get(&st.db, id) else { return Ok(()) };
            cleaned(input.repo_path.as_deref()) != cleaned(p.repo_path.as_deref())
                || input.worktree_copy.as_ref().is_some_and(|l| copy(l).as_ref() != Some(&p.worktree_copy))
                || input.worktree_install.is_some_and(|i| i != p.worktree_install)
                || input.worktree_setup.as_deref().is_some_and(|s| cleaned(Some(s)) != cleaned(p.worktree_setup.as_deref()))
                || input.preview_command.as_deref().is_some_and(|c| cleaned(Some(c)) != cleaned(p.preview_command.as_deref()))
        }
        None => {
            cleaned(input.repo_path.as_deref()).is_some()
                || input.worktree_copy.as_ref().is_some_and(|l| copy(l).is_none_or(|l| !l.is_empty()))
                || input.worktree_install == Some(false)
                || cleaned(input.worktree_setup.as_deref()).is_some()
                || cleaned(input.preview_command.as_deref()).is_some()
        }
    };
    if folder_changed {
        return no(project_folder(host), "host_only");
    }
    let merge_changed = match id {
        Some(id) => gizai_core::projects::get(&st.db, id).is_ok_and(|p| input.lead_may_merge.is_some_and(|m| m != p.lead_may_merge)),
        None => input.lead_may_merge == Some(true),
    };
    if merge_changed {
        return no(project_merge(host), "host_only");
    }
    Ok(())
}

/// `save_settings` from a device: the programs Hersir starts, the data folder, the Editor's folders, how pushes reach
/// GitHub, the preview ports, and memory and CPU for agent runs stay as they are on the host; the rest of the form
/// works. A field left out keeps what was saved, as `save_settings` does.
fn settings_fields(st: &AppState, host: &str, args: &Value) -> Result<(), (String, String)> {
    let Some(s) = args.get("settings").and_then(|v| serde_json::from_value::<runs::Settings>(v.clone()).ok()) else {
        return Ok(());
    };
    let saved = |key: &str| gizai_core::settings::get::<String>(&st.db, key).ok().flatten();
    if cleaned(s.claude_bin.as_deref()) != cleaned(saved("claude_bin").as_deref())
        || cleaned(s.gh_bin.as_deref()) != cleaned(saved("gh_bin").as_deref())
    {
        return no(settings_programs(host), "host_only");
    }
    if !s.data_dir.trim().is_empty() && s.data_dir != st.data_dir.display().to_string() {
        return no(settings_data(host), "host_only");
    }
    let roots = gizai_core::editor::roots(&st.db);
    if s.editor_roots != roots {
        let places = gizai_core::folders::Places::without_checkouts(&st.db);
        if gizai_core::editor::clean_roots(&s.editor_roots, &places).ok().as_ref() != Some(&roots) {
            return no(settings_editor(host), "host_only");
        }
    }
    if s.push_over != crate::github::push_over_name(st) {
        return no(settings_push(host), "host_only");
    }
    let shots = gizai_core::screenshots::limits(&st.db);
    if s.preview_port_from.is_some_and(|p| p != shots.port_from) || s.preview_port_to.is_some_and(|p| p != shots.port_to) {
        return no(settings_ports(host), "host_only");
    }
    let per_run_shown = s.runs_memory_per_run_shown_gb.unwrap_or_else(|| crate::run_memory::per_run_gb(st));
    if s.runs_memory_gb.is_some_and(|gb| gb != crate::run_memory::setting_gb(st))
        || s.runs_memory_per_run_gb.is_some_and(|gb| gb != per_run_shown)
        || s.runs_cpu_cores.is_some_and(|c| c != crate::run_cpu::setting(st))
    {
        return no(settings_limits(host), "host_only");
    }
    Ok(())
}

// ---- running a call ----

/// The app's runner: the command itself, on the async runtime, waited for on the call's own thread. A test may give it
/// a mock app (`tauri::test::mock_builder`) that manages the host's `AppState`.
pub fn tauri_runner<Rt: Runtime>(app: AppHandle<Rt>) -> Runner {
    Arc::new(move |st: &AppState, cmd: &str, args: Value| match run(app.clone(), cmd, args) {
        Some(running) => tauri::async_runtime::block_on(running),
        None => Err(unknown_command(&crate::cloud::computer_name(st))),
    })
}

/// What a host runs for a device's call (`Remote::set_handler`): `check`, then the command (`runner`), then a write in
/// `remote_log`. A command's own error is `failed`. The session's own commands (`SESSION`) and the files a device asks
/// for (`files::FILES_OUT`: their answer names the file, which the session sends as a blob) aren't the runner's; a
/// device's `remote:` paths are read from this host's uploads (`files::resolve`).
pub fn handler(runner: Runner) -> Handler {
    Arc::new(move |st: &AppState, caller: &Caller, cmd: &str, args: &Value| {
        check(st, caller, cmd, args)?;
        match cmd {
            "remote_directory" => return Ok(super::directory::of_this(st)),
            "remote_take_upload" => return super::files::take_upload(st, caller, args),
            "remote_push_set" => return super::push::set(st, caller, args),
            c if super::files::FILES_OUT.contains(&c) => return super::files::file_out(st, cmd, args),
            _ => {}
        }
        let write = writes(cmd);
        // a queued message is gone once it is sent or removed: its chat is read first
        let before = if write { target_of(cmd).and_then(|t| t.of(st, args, None)) } else { None };
        let local = super::files::resolve(st, cmd, args);
        let answer = runner(st, cmd, local).map_err(|m| (m, "failed".to_string()))?;
        let answer = if cmd == "check_files" { super::files::unresolve_check(st, args, answer) } else { answer };
        if write {
            let target = before.or_else(|| target_of(cmd).and_then(|t| t.of(st, args, Some(&answer))));
            log_write(st, &caller.device_id, cmd, target.as_deref());
        }
        Ok(answer)
    })
}

// ---- the terminal app (GA-404, contract C1) ----

/// The terminal app's caller: a client on this computer's socket with the terminal key (`client`), named "Terminal",
/// with scope "full".
pub const TERMINAL: &str = "Terminal";
/// The terminal's id in `remote_log`, where a device's id is: `remote_device_log` with it lists the terminal's writes.
pub const TERMINAL_ID: &str = "terminal";

/// A command that works in Hersir's window only (`HOST_ONLY` but not `LOCAL`): the Editor and cards by hand, the Docs
/// page's server, the other computers this one shows, the window's own and the onboarding's end. Its kind is `host_only`.
pub const WINDOW_ONLY: &str = "This can only be done in Hersir's window.";

/// A command this Hersir doesn't know (a newer terminal app). Its kind is `unknown`.
pub const TERMINAL_UNKNOWN: &str = "Update Hersir to do this from the terminal.";

/// The terminal app as a caller: "Terminal", scope "full".
pub fn terminal_caller() -> Caller {
    Caller { device_id: TERMINAL_ID.into(), name: TERMINAL.into(), scope: "full".into() }
}

/// What Hersir runs for a terminal's call (`client`): its answer, or the refusal's sentence and kind.
pub type TerminalHandler = Arc<dyn Fn(&AppState, &str, &Value) -> Result<Value, (String, String)> + Send + Sync>;

/// Whether the terminal may call `cmd`, before any argument is read: a command of `ALLOWED` (as a "full" device: Run,
/// Stop, Continue and approvals too) or of `LOCAL`. A command of `HOST_ONLY` that isn't on `LOCAL` is the window's
/// (`WINDOW_ONLY`, `host_only`), any other one unknown (`TERMINAL_UNKNOWN`, `unknown`). Unlike a device's call, nothing
/// of its arguments is refused: the terminal runs on this computer, as you, so the project's folder and setup commands,
/// the Settings that only this computer changes, its file paths and its clipboard are the terminal's as they are the
/// window's.
pub fn check_terminal(cmd: &str) -> Result<(), (String, String)> {
    if ALLOWED.contains(&cmd) || LOCAL.contains(&cmd) {
        return Ok(());
    }
    if HOST_ONLY.contains(&cmd) { no(WINDOW_ONLY.into(), "host_only") } else { no(TERMINAL_UNKNOWN.into(), "unknown") }
}

/// The app's runner for the terminal: a command of `ALLOWED` as `run` runs it, one of `LOCAL` as `run_local` does, on
/// the async runtime, waited for on the call's own thread. A test may give it a mock app (`tauri::test::mock_builder`)
/// that manages the host's `AppState`.
pub fn terminal_runner<Rt: Runtime>(app: AppHandle<Rt>) -> Runner {
    Arc::new(move |_st: &AppState, cmd: &str, args: Value| {
        let running = if ALLOWED.contains(&cmd) { run(app.clone(), cmd, args) } else { run_local(app.clone(), cmd, args) };
        match running {
            Some(running) => tauri::async_runtime::block_on(running),
            None => Err(TERMINAL_UNKNOWN.into()),
        }
    })
}

/// What Hersir runs for a terminal's call (`client::Clients::set_handler`): `check_terminal`, then the command
/// (`runner`), then a write in `remote_log` under `TERMINAL_ID`, as a device's writes are kept. A command's own error is
/// `failed`. `open_file` and `screenshot_bytes` answer the file on this computer (`file_here`).
pub fn terminal_handler(runner: Runner) -> TerminalHandler {
    Arc::new(move |st: &AppState, cmd: &str, args: &Value| {
        check_terminal(cmd)?;
        if super::files::FILES_OUT.contains(&cmd) {
            return file_here(st, cmd, args);
        }
        let write = writes(cmd) || local_writes(cmd);
        let target_of = |c: &str| target_of(c).or_else(|| local_target_of(c));
        // a queued message is gone once it is sent or removed: its chat is read first
        let before = if write { target_of(cmd).and_then(|t| t.of(st, args, None)) } else { None };
        let answer = runner(st, cmd, args.clone()).map_err(|m| (m, "failed".to_string()))?;
        if write {
            let target = before.or_else(|| target_of(cmd).and_then(|t| t.of(st, args, Some(&answer))));
            log_write(st, TERMINAL_ID, cmd, target.as_deref());
        }
        Ok(answer)
    })
}

/// `open_file { id }` and `screenshot_bytes { fileId }` for the terminal (contract C1): `{ "path", "mime" }`, the file
/// Hersir keeps on this computer, by its absolute path; nothing is copied. A client reads it and never changes it (it
/// is Hersir's stored file: one to open in another app is copied first). A screenshot must be a run's, as in the window.
fn file_here(st: &AppState, cmd: &str, args: &Value) -> Result<Value, (String, String)> {
    let failed = |message: String| (message, "failed".to_string());
    let key = if cmd == "open_file" { "id" } else { "fileId" };
    let Some(id) = args.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) else {
        return Err(failed(format!("command {cmd} missing required key {key}")));
    };
    let f = if cmd == "screenshot_bytes" {
        gizai_core::screenshots::shot(&st.db, id).map_err(|e| failed(e.to_string()))?
    } else {
        gizai_core::files::get(&st.db, id).map_err(|e| failed(e.to_string()))?
    };
    let path = gizai_core::files::blob_path(&st.data_dir, &f.sha256);
    if !path.is_file() {
        return Err(failed(format!("Hersir can't find the file {} on this computer.", f.name)));
    }
    let path = std::path::absolute(&path).unwrap_or(path);
    Ok(serde_json::json!({ "path": path.to_string_lossy(), "mime": f.mime }))
}

// ---- remote_log ----

/// What a device's write was about: the argument that names it.
#[derive(Debug, Clone, Copy)]
enum Target {
    /// A card, by its id.
    Task(&'static str),
    /// Cards, by their ids.
    Tasks(&'static str),
    /// A card made now from its input: the answer is its id.
    NewTask(#[allow(dead_code)] &'static str),
    /// A run, by its id: its card, else its chat.
    Run(&'static str),
    /// A chat, by its id; for a message that names none (null) it is the answer: the main chat.
    Chat(&'static str),
    /// What the Chief asked in a chat (HT-7), by its message's id: its chat.
    Item(&'static str),
    /// A queued message of a chat, by its id.
    Queued(&'static str),
    /// A call that waits for approval, by its id: its chat.
    Pending(&'static str),
    /// Calls that wait, by their ids: the first one's chat.
    Pendings(&'static str),
    /// A project, by its id; a new project (null) is the answer.
    Project(&'static str),
}

impl Target {
    /// The card's identifier, the chat's title or the project's key, as `remote_log` keeps it.
    fn of(self, st: &AppState, args: &Value, answer: Option<&Value>) -> Option<String> {
        let text = |key: &str| args.get(camel(key)).and_then(Value::as_str).map(String::from);
        let list = |key: &str| args.get(camel(key)).and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect::<Vec<_>>()).unwrap_or_default();
        let answered = || answer.and_then(Value::as_str).map(String::from);
        let one = |sql: &str, id: &str| -> Option<String> {
            st.db.read(|c| Ok(c.query_row(sql, [id], |r| r.get::<_, Option<String>>(0))?)).ok().flatten()
        };
        let card = |id: &str| one("SELECT identifier FROM tasks WHERE id = ?1", id);
        let chat = |id: &str| one("SELECT coalesce(nullif(trim(title), ''), 'a chat') FROM chat_threads WHERE id = ?1", id);
        match self {
            Target::Task(k) => text(k).and_then(|id| card(&id)),
            Target::Tasks(k) => {
                let cards: Vec<String> = list(k).iter().filter_map(|id| card(id)).collect();
                match cards.len() {
                    0 => None,
                    1..=3 => Some(cards.join(", ")),
                    n => Some(format!("{} and {} more", cards[..3].join(", "), n - 3)),
                }
            }
            Target::NewTask(_) => answered().and_then(|id| card(&id)),
            Target::Run(k) => text(k).and_then(|id| {
                one("SELECT t.identifier FROM runs r JOIN tasks t ON t.id = r.task_id WHERE r.id = ?1", &id)
                    .or_else(|| one("SELECT chat_thread_id FROM runs WHERE id = ?1", &id).and_then(|t| chat(&t)))
            }),
            Target::Chat(k) => text(k).or_else(answered).and_then(|id| chat(&id)),
            Target::Item(k) => text(k).and_then(|id| one("SELECT thread_id FROM chat_messages WHERE id = ?1", &id)).and_then(|t| chat(&t)),
            Target::Queued(k) => text(k).and_then(|id| one("SELECT thread_id FROM chat_queue WHERE id = ?1", &id)).and_then(|t| chat(&t)),
            Target::Pending(k) => text(k).and_then(|id| one("SELECT thread_id FROM pending_actions WHERE id = ?1", &id)).and_then(|t| chat(&t)),
            Target::Pendings(k) => list(k).first().and_then(|id| one("SELECT thread_id FROM pending_actions WHERE id = ?1", id))
                .and_then(|t| chat(&t)),
            Target::Project(k) => text(k).or_else(answered).and_then(|id| one("SELECT key FROM projects WHERE id = ?1", &id)),
        }
    }
}

/// A device's write, kept in `remote_log`; writes older than `LOG_DAYS` go.
pub(crate) fn log_write(st: &AppState, device_id: &str, cmd: &str, target: Option<&str>) {
    let at = now();
    let since = at - LOG_DAYS * 24 * 60 * 60 * 1000;
    let device = device_id.to_ascii_lowercase();
    let done = st.db.write(None, |w| {
        let c = w.conn();
        c.execute("INSERT INTO remote_log(device_id, at, cmd, target) VALUES (?1, ?2, ?3, ?4)", rusqlite::params![device, at, cmd, target])?;
        c.execute("DELETE FROM remote_log WHERE at < ?1", [since])?;
        Ok(())
    });
    if let Err(e) = done {
        eprintln!("hersir: keeping a device's write in remote_log failed: {e}");
    }
}

/// A write a device made on this host (`RemoteAction`): when, the command, and its card or chat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteAction {
    pub at: i64,
    pub cmd: String,
    pub target: Option<String>,
}

/// `remote_device_log`: the device's last `LOG_SHOWN` writes here in the last `LOG_DAYS` days, newest first.
pub fn device_log(st: &AppState, device_id: &str) -> Result<Vec<RemoteAction>, String> {
    let since = now() - LOG_DAYS * 24 * 60 * 60 * 1000;
    let device = device_id.trim().to_ascii_lowercase();
    st.db.read(|c| {
        let mut q = c.prepare("SELECT at, cmd, target FROM remote_log WHERE device_id = ?1 AND at >= ?2 ORDER BY at DESC, id DESC LIMIT ?3")?;
        let rows = q.query_map(rusqlite::params![device, since, LOG_SHOWN as i64], |r| {
            Ok(RemoteAction { at: r.get(0)?, cmd: r.get(1)?, target: r.get(2)? })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }).map_err(|e| e.to_string())
}

