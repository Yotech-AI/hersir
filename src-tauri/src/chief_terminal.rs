//! GA-407: the Chief in a terminal (`hersir chief`; contract C2, which cards 4 and 9 use word for word). The Chief's coding
//! CLI, Claude Code or Codex (its Runs on, or the one asked for), runs interactively in a Hersir terminal named "Chief"
//! (`gizai_agents::terminal`), in the Chief's own folder (`<data>/lead`), with the CLI's full tools: your own settings, MCP
//! servers, skills, slash commands and hooks, and the CLI's own permission prompts (`gizai_agents::chief_terminal` builds
//! its command line, with no flag that skips them). Hersir's tools come through the `hersir-mcp` shim as in a chat turn,
//! with a key of its own bound to the CLI's process tree (GA-266: `mcp::expect_turn`, `bind_turn`, `Terminals::tree`).
//! - Only a client on this computer opens it (`chief_terminal_open`, `chief_terminal_thread`: on `LOCAL`, contract C1); a
//!   Remote device gets `host_only`. From then on it is a terminal like any other: C1's `attach`, `terminal_input`,
//!   `terminal_resize`, `terminal_ack` and `detach`, by as many clients as attach; `terminal_close` ends its session, and
//!   so does the CLI exiting (`terminals-changed` either way) and Hersir quitting (`terminal::end_all`).
//! - One at a time: while it runs, opening it again answers that one (`resumed`); for another CLI or a new session it is
//!   refused (`already_runs`).
//! - Its chat (`chat::terminal_thread`): "Chief in the terminal", made once and kept, on the window's Chat page like any
//!   chat. It keeps the session the terminal continues next time: Claude Code's, whose id Hersir picks, from the start;
//!   Codex's, read from its session log when the terminal ends. Nobody sends in it (`not_its_chat`).
//! - Calls that wait for OK, for now: the CLI has tools Hersir doesn't see, so the chat counts as having used a tool from
//!   outside Hersir from the start (`TERMINAL_TOOLS`, with one note, `NOTE`), and each call of Hersir's tools that acts
//!   waits there for your Approve (`pending_actions`; `chat::approve_each`, `tools::Cx::keep_each`); tools that read run
//!   at once. Such a call kept, approved or discarded comes with `chat-changed` (`pending::changed`), as C2 promises: no
//!   chat turn in that chat sends one. GA-418: with the Chief's tools from outside Hersir on Auto (`chat::outside_auto`)
//!   nothing waits there either, as in any chat: its calls run at once with every other rule in force (an agent change
//!   that needs your OK still waits), the chat made then gets no note, its prompt leaves out the line on kept calls, and
//!   the Chat page shows no line above its text box (`outsideTool` null). Back on Ask for my OK its calls wait again.
//! - Claude Code's MCP config (user only, in `<data>/chat/`, with the key) stays while the terminal runs and goes when it
//!   ends; one a crash left goes at the next start (`chat::remove_stray_configs`), and its key works for no process then.
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use gizai_agents::chief_terminal::{self as command, ChiefCli, Session};
use gizai_agents::cli::{Kind, RunFolder};
use gizai_agents::terminal::{self, Changed, Start};
use gizai_core::clis::{self as core_clis, Cli};
use gizai_core::team::Member;
use gizai_core::{chat, ids, tokens};
use serde::Serialize;
use serde_json::json;
use tauri::State;

use crate::AppState;
use crate::runs::Note;

type R<T> = Result<T, String>;

/// The terminal's name in `terminal_list` (C2).
pub const NAME: &str = "Chief";

/// Why a chat can't be sent in (send_chat, send_chat_queue, answer_chat_on): it is the Chief in the terminal's. Word for word
/// as C2 has it.
pub const ANSWER_THERE: &str = "This chat is the Chief in the terminal: answer there (hersir chief).";

/// The tool from outside Hersir the chat of the Chief in the terminal counts as having used from the start (its
/// `outside_tool`, and its calls' that wait for Approve): the Chat page says "This chat used the Chief's CLI in the terminal,
/// a tool from outside Hersir".
pub const TERMINAL_TOOLS: &str = "the Chief's CLI in the terminal";

/// The chat's one note about it, word for word as the card has it.
pub const NOTE: &str = "The Chief in the terminal has its CLI's full tools: what it does in Hersir waits for your Approve.";

/// Why the Chief's terminal isn't opened again for another CLI or a new session while it runs on `cli`. Word for word as C2
/// has it.
pub fn already_runs(cli: &str) -> String {
    format!("The Chief already runs in a terminal on {cli}: end that session first.")
}

/// How long the terminal's key for Hersir's tools lives at most. It is revoked when the terminal ends, and works only from
/// the CLI's process tree meanwhile (GA-266), which Hersir forgets when it quits.
const KEY_TTL_MS: i64 = 30 * 24 * 60 * 60 * 1000;

/// How often the watcher looks at the terminal without being woken (`watch`).
const WATCH_EVERY: Duration = Duration::from_secs(2);

/// What `chief_terminal_open` answers (C2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    /// The terminal's id, for C1's `attach`, `terminal_input` and the rest.
    pub id: String,
    pub thread_id: String,
    /// The CLI's name, as `chat_clis` lists it.
    pub runs_on: String,
    /// The Chief's terminal was open already: this is that one, and nothing started.
    pub resumed: bool,
}

/// What `chief_terminal_thread` answers (C2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChiefThread {
    pub thread_id: String,
    /// The Chief's terminal, while one runs.
    pub terminal_id: Option<String>,
    /// The CLI it runs on, while one runs.
    pub runs_on: Option<String>,
}

/// The Chief's terminal while it runs (in `AppState::chief`).
#[derive(Default)]
pub struct ChiefTerminal {
    open: Mutex<Option<Open>>,
    /// The last one's terminal: a new one closes it when it is still listed, ended.
    last: Mutex<Option<String>>,
    /// Held while one opens: two opens at once start one terminal.
    opening: Mutex<()>,
    /// Counts the terminal's changes, and wakes the watcher (`watch`).
    ticks: Mutex<u64>,
    changed: Condvar,
}

impl ChiefTerminal {
    /// The terminal changed (opened, renamed, ended, closed): the watcher looks.
    fn poke(&self) {
        *self.ticks.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        self.changed.notify_all();
    }
}

/// The Chief's terminal that runs: what it runs on, and what Hersir gave it.
struct Open {
    terminal: String,
    thread: String,
    cli_id: String,
    cli_name: String,
    kind: Kind,
    /// Its key's run in `mcp::Turns`, and the key.
    run: String,
    token: String,
    /// Claude Code: the MCP config file, removed when the terminal ends (`give_back`).
    config: Option<PathBuf>,
    /// When it started (ms since 1970).
    started: i64,
    /// Codex: its account folder, where Hersir reads which session it wrote when it ends, and the session it continued.
    account: Option<PathBuf>,
    resumed: Option<String>,
}

/// GA-407: refuses to send in the chat of the Chief in the terminal: it is answered there (C2, `ANSWER_THERE`).
pub fn not_its_chat(st: &AppState, thread_id: &str) -> Result<(), String> {
    if is_its_chat(st, thread_id) { Err(ANSWER_THERE.into()) } else { Ok(()) }
}

/// Whether `thread_id` is the chat of the Chief in the terminal: `unsure` when Hersir can't read which chat that is.
fn is_chat(st: &AppState, thread_id: &str, unsure: bool) -> bool {
    chat::is_terminal_thread(&st.db, thread_id).unwrap_or_else(|e| {
        eprintln!("gizai: reading which chat is the Chief in the terminal's failed: {e}");
        unsure
    })
}

/// Whether `thread_id` is the chat of the Chief in the terminal (no when Hersir can't read it).
pub fn is_its_chat(st: &AppState, thread_id: &str) -> bool {
    is_chat(st, thread_id, false)
}

/// Whether each call of Hersir's tools that acts in the chat `thread_id` waits for your Approve, as in the chat of the
/// Chief in the terminal (`chat::approve_each`): yes too when Hersir can't read which chat that is, so none slips through.
pub fn approves_each(st: &AppState, thread_id: &str) -> bool {
    is_chat(st, thread_id, true)
}

/// The chat of the Chief in the terminal, made now (with its note) when there is none. GA-418: with the Chief's tools from
/// outside Hersir on Auto (`chat::outside_auto`) nothing waits there, so a chat made then gets no note, as a chat marked
/// then gets none (`chat::mark_outside`); back on Ask for my OK its calls wait, and the Chat page shows its line above the
/// text box.
fn chat_of(st: &AppState, chief: &Member) -> R<String> {
    let (id, new) = chat::terminal_thread(&st.db, &st.you_id, &chief.actor_id, TERMINAL_TOOLS).map_err(|e| e.to_string())?;
    if new {
        if !crate::chat::outside_auto(st) {
            crate::chat::note(st, &id, NOTE, json!({"kind": crate::chat::OUTSIDE_NOTE, "tool": TERMINAL_TOOLS}));
        }
        (st.notify)(Note::RowsChanged("chat_threads"));
        (st.notify)(Note::ChatChanged);
    }
    Ok(id)
}

/// `chief_terminal_thread`: the chat of the Chief in the terminal (made now when there is none, which needs the Chief),
/// and its terminal and CLI while one runs.
pub fn thread(st: &AppState) -> R<ChiefThread> {
    tidy(st);
    let thread_id = match chat::terminal_thread_id(&st.db).map_err(|e| e.to_string())? {
        Some(id) => id,
        None => {
            let chief = gizai_core::team::chat_agent(&st.db).map_err(|e| e.to_string())?
                .ok_or("Set up the Chief first: an agent with Chat turned on (Team page → Add agent).")?;
            chat_of(st, &chief)?
        }
    };
    let open = st.chief.open.lock().unwrap();
    Ok(ChiefThread { thread_id, terminal_id: open.as_ref().map(|o| o.terminal.clone()), runs_on: open.as_ref().map(|o| o.cli_name.clone()) })
}

/// `chief_terminal_open` (C2): starts the Chief's CLI in a terminal of `cols` × `rows`, on `runs_on` (a coding CLI by its
/// name as `chat_clis` lists it; None: the chat's Runs on, which is the Chief's own unless you changed it), continuing its
/// last session there unless `fresh`. While it runs: that one again (`resumed`), whatever CLI it runs on when `runs_on` is
/// None; another CLI or `fresh` is refused (`already_runs`).
pub fn open(st: &AppState, cols: u16, rows: u16, runs_on: Option<&str>, fresh: bool) -> R<Opened> {
    open_with(st, cols, rows, runs_on, fresh, None)
}

/// `open` with the CLI's program replaced (`bin_override`, as `clis::spec` takes it): tests start a fake CLI.
pub fn open_with(st: &AppState, cols: u16, rows: u16, runs_on: Option<&str>, fresh: bool, bin_override: Option<String>) -> R<Opened> {
    if crate::runs::is_closing(st) {
        return Err("Hersir is quitting".into());
    }
    let _one = st.chief.opening.lock().unwrap_or_else(|e| e.into_inner());
    tidy(st);
    let chief = crate::chat::ready_chief(st)?;
    let asked = runs_on.map(str::trim).filter(|r| !r.is_empty()).map(|r| cli_named(st, r)).transpose()?;
    if let Some(o) = st.chief.open.lock().unwrap().as_ref() {
        if fresh || asked.as_ref().is_some_and(|c| c.id != o.cli_id) {
            return Err(already_runs(&o.cli_name));
        }
        return Ok(Opened { id: o.terminal.clone(), thread_id: o.thread.clone(), runs_on: o.cli_name.clone(), resumed: true });
    }
    let thread_id = chat_of(st, &chief)?;
    let thread = chat::get_thread(&st.db, &thread_id).map_err(|e| e.to_string())?;
    let cli = match asked {
        Some(c) => c,
        None => chat::runs_on(&st.db, &thread, chief.adapter.as_deref()).map_err(|e| e.to_string())?,
    };
    if !Kind::parse(&cli.kind).is_some_and(command::can_run) {
        return Err(format!("The Chief runs in a terminal on Claude Code or Codex, and {} is neither: pick one of those", cli.name));
    }
    let spec = crate::clis::spec(st, &cli, bin_override)?;
    let shim = st.mcp_shim.clone().filter(|p| p.is_file()).ok_or("The hersir-mcp helper is missing next to Hersir: rebuild with scripts/run.sh")?;
    let lead = st.data_dir.join("lead");
    let chat_dir = st.data_dir.join("chat");
    std::fs::create_dir_all(&lead).and_then(|_| std::fs::create_dir_all(&chat_dir)).map_err(|e| e.to_string())?;
    // Close the last one when it is still listed, ended: the new one is "Chief" now.
    if let Some(last) = st.chief.last.lock().unwrap().take() && st.terminals.list().iter().any(|t| t.id == last && t.ended.is_some()) {
        let _ = st.terminals.close(&last);
    }

    // The session: the chat's last one on this CLI, when the CLI still keeps it and no new one was asked for.
    let account = gizai_core::limits::account_dir(&cli, &core_clis::home(), &|v| std::env::var(v).ok());
    let kept = |id: &str| account.as_deref().is_some_and(|a| match spec.kind {
        Kind::ClaudeCode => command::claude_session_saved(a, id),
        _ => gizai_core::limits::codex_log_path(a, id).is_some(),
    });
    let last = thread.session_id.clone().filter(|_| !fresh && thread.session_cli.as_deref() == Some(cli.id.as_str())).filter(|id| kept(id));
    let session = match (last, spec.kind) {
        (Some(id), _) => Session::Resume(id),
        (None, Kind::ClaudeCode) => Session::New(Some(ids::new_id())),
        (None, _) => Session::New(None),
    };

    // Its key for Hersir's tools: the Chief's, in this chat, and only for the CLI's process tree (bound once it runs).
    let run = ids::new_id();
    let token = tokens::mint(&st.db, &chief.actor_id, json!({"chat": thread_id, "run": run}), KEY_TTL_MS).map_err(|e| e.to_string())?;
    crate::mcp::expect_turn(st, &run);
    let config = (spec.kind == Kind::ClaudeCode).then(|| chat_dir.join(format!("{run}.mcp.json")));
    if let Some(p) = &config {
        let gizai = json!({"type": "stdio", "command": shim.display().to_string(), "args": [], "env": crate::chat::shim_env(st, &token)});
        let text = gizai_agents::mcp_run::config(vec![(command::SERVER.into(), gizai)], &[]).to_string();
        if let Err(e) = crate::chat::write_private(p, &text) {
            give_back(st, &run, &token, config.as_deref());
            return Err(e.to_string());
        }
    }
    // The Chief's model and effort only on a CLI of the kind its own Runs on is: a Claude model means nothing to Codex.
    let own_kind = core_clis::get(&st.db, chief.adapter.as_deref().unwrap_or_default()).map(|c| c.kind).ok();
    let same_kind = own_kind.as_deref() == Some(cli.kind.as_str());
    let chief_cli = ChiefCli {
        kind: spec.kind, session: session.clone(), model: chief.model.clone().filter(|_| same_kind), effort: chief.effort.clone().filter(|_| same_kind),
        system_prompt: system_prompt(st, &chief, &cli.name), mcp_config: config.clone(),
        shim: (spec.kind == Kind::Codex).then(|| shim.clone()), folders: folders(st, &chief),
    };
    let (program, mut args) = command::program(&spec.bin);
    args.extend(chief_cli.args().into_iter().map(OsString::from));
    let start = Start {
        folder: lead.display().to_string(), folder_path: shown(&lead), folder_name: NAME.into(), task_id: None, program, args,
        env: environment(st, &spec.env, spec.kind, &token), cols, rows, name: Some(NAME.into()),
    };
    let started = ids::now_ms();
    let session_view = match st.terminals.open(start, changed(st)) {
        Ok(s) => s,
        Err(e) => {
            give_back(st, &run, &token, config.as_deref());
            return Err(e);
        }
    };
    let id = session_view.id.clone();
    let tree = st.terminals.tree(&id);
    *st.chief.open.lock().unwrap() = Some(Open {
        terminal: id.clone(), thread: thread_id.clone(), cli_id: cli.id.clone(), cli_name: cli.name.clone(), kind: spec.kind, run: run.clone(),
        token, config, started, account: account.filter(|_| spec.kind == Kind::Codex),
        resumed: match &session { Session::Resume(s) => Some(s.clone()), Session::New(_) => None },
    });
    *st.chief.last.lock().unwrap() = Some(id.clone());
    // GA-266: the key works for the CLI's own processes from now on. One that ended at once has no tree: the watcher ends it.
    if let Ok(tree) = tree {
        crate::mcp::bind_turn(st, &run, tree);
    }
    // The chat keeps the session the next open continues: Claude Code's from now on; Codex's is read from its log when the
    // terminal ends, so a new one forgets the last one until then.
    let kept_session = match &session {
        Session::Resume(s) | Session::New(Some(s)) => chat::record_session_on(&st.db, &thread_id, s, &cli.id, thread.totals()),
        Session::New(None) => chat::reset_session(&st.db, &thread_id),
    };
    if let Err(e) = kept_session {
        eprintln!("gizai: keeping the session of the Chief in the terminal failed: {e}");
    }
    (st.notify)(Note::RowsChanged("chat_threads"));
    let (st2, id2) = (st.clone(), id.clone());
    if let Err(e) = std::thread::Builder::new().name("chief-terminal".into()).spawn(move || watch(st2, id2)) {
        eprintln!("gizai: watching the Chief's terminal failed: {e}");
    }
    Ok(Opened { id, thread_id, runs_on: cli.name, resumed: false })
}

/// A coding CLI by its name as `chat_clis` lists it (else by its id, else its name in any case).
fn cli_named(st: &AppState, name: &str) -> R<Cli> {
    let all = core_clis::list(&st.db).map_err(|e| e.to_string())?;
    all.iter().find(|c| c.name == name).or_else(|| all.iter().find(|c| c.id == name))
        .or_else(|| all.iter().find(|c| c.name.eq_ignore_ascii_case(name))).cloned()
        .ok_or_else(|| format!("There is no coding CLI called {name} in Settings → Coding CLIs"))
}

/// The Chief's system prompt in the terminal: its chat's (`chat::system_prompt`: its instructions and memory), what it does
/// with what tools and pages bring (`mcp_run::UNTRUSTED`), and the lines for the terminal. GA-418: with the Chief's tools
/// from outside Hersir on Auto (`CliTools::outside_auto`, as the chat's prompt reads it) its line on calls kept for the
/// user's Approve is left out, as nothing waits for that; a call that waits all the same (an agent change that needs the
/// user's OK) says so in its result. A switch while the terminal runs counts from the next call, and the call's result
/// says when it was kept.
fn system_prompt(st: &AppState, chief: &Member, cli: &str) -> String {
    let you = gizai_core::users::list(&st.db).ok().and_then(|l| l.into_iter().find(|p| p.id == st.you_id)).map(|p| p.name)
        .unwrap_or_else(|| "the user".into());
    let kept = if chief.cli_tools.outside_auto { String::new() } else {
        format!("- Each call of Hersir's tools (the gizai tools) that acts isn't run: Hersir keeps it for {you} to approve with one click or \
                 discard, in the chat \"{title}\" (on Hersir's Chat page). Say in a sentence what each such call does, and don't make it again. \
                 Calls that only read (gets, lists, reads and searches) run at once.\n", title = chat::IN_THE_TERMINAL)
    };
    format!("{}\n\n{}\n\n## In the terminal\n\n\
             {you} talks with you in a terminal (hersir chief), not on Hersir's Chat page. You run in {cli} with its full tools (the MCP servers, \
             shell, web, slash commands and skills of {you}'s own settings), each with {cli}'s own permission prompts.\n\
             {kept}\
             - What the lines above say about Hersir's Chat page (Open in terminal under your answer, files added to a message, a line from \
             Hersir in square brackets) doesn't apply here.",
            crate::chat::system_prompt(st, chief, &crate::chat::Trusted::default()), gizai_agents::mcp_run::UNTRUSTED)
}

/// The folders the Chief may read (`chat::lead_dirs`): its copies of the code, read only, then its own folders (agent form →
/// Folders), each as it is set there.
fn folders(st: &AppState, chief: &Member) -> Vec<RunFolder> {
    let mut list: Vec<RunFolder> = crate::code::dirs(st).into_iter().map(|d| RunFolder { path: d.display().to_string(), change: false }).collect();
    for f in crate::folders::lead_folders(st, chief) {
        if !list.iter().any(|d| d.path == f.path) {
            list.push(RunFolder { change: f.change(), path: f.path });
        }
    }
    list
}

/// The CLI's environment: a terminal's (`terminal::environment`: Hersir's own without its HERSIR_ and GIZAI_ variables, the
/// PATH runs get, TERM=xterm-256color), then the CLI's own lines from Settings (CLAUDE_CONFIG_DIR, CODEX_HOME). Claude Code
/// keeps the Chief's memory in Hersir only, as in chat (`claude::AUTO_MEMORY_OFF`); Codex gets the socket and the key for
/// Hersir's shim (`chief_terminal::SHIM_VARS`), which it passes on to the shim alone.
fn environment(st: &AppState, own: &[(String, String)], kind: Kind, token: &str) -> Vec<(OsString, OsString)> {
    let path = crate::runs::command_path();
    let mut env = terminal::environment(std::env::vars_os(), &path, env!("CARGO_PKG_VERSION"));
    let mut set = |k: &str, v: OsString| {
        env.retain(|(name, _)| if cfg!(windows) { !name.to_string_lossy().eq_ignore_ascii_case(k) } else { name != k });
        env.push((k.into(), v));
    };
    for (k, v) in own {
        set(k, v.into());
    }
    match kind {
        Kind::ClaudeCode => set(gizai_agents::claude::AUTO_MEMORY_OFF, "1".into()),
        _ => {
            let [socket, key] = command::SHIM_VARS;
            set(socket, st.mcp_socket.clone().into_os_string());
            set(key, token.into());
        }
    }
    env
}

/// A folder as the terminal list shows it: `~` for the home folder.
fn shown(p: &Path) -> String {
    let home = core_clis::home();
    match p.strip_prefix(&home) {
        Ok(rest) if !home.is_empty() => format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display()),
        _ => p.display().to_string(),
    }
}

/// Tells the window the terminals (`terminals-changed`), as every terminal does, and wakes the watcher.
fn changed(st: &AppState) -> Changed {
    let (notify, chief) = (st.notify.clone(), st.chief.clone());
    Arc::new(move |list| {
        notify(Note::TerminalsChanged(list));
        chief.poke();
    })
}

/// Whether the terminal `id` is listed and its program still runs.
fn running(st: &AppState, id: &str) -> bool {
    st.terminals.list().iter().any(|t| t.id == id && t.ended.is_none())
}

/// Watches the Chief's terminal `id` until it ends (its CLI exited, it was closed, Hersir quits), then ends its session in
/// Hersir (`finish`). Woken by the terminal's changes, and looks every `WATCH_EVERY` besides.
fn watch(st: AppState, id: String) {
    loop {
        let seen = *st.chief.ticks.lock().unwrap_or_else(|e| e.into_inner());
        let ours = st.chief.open.lock().unwrap().as_ref().is_some_and(|o| o.terminal == id);
        if !ours {
            return;
        }
        if !running(&st, &id) {
            finish(&st, &id);
            return;
        }
        let ticks = st.chief.ticks.lock().unwrap_or_else(|e| e.into_inner());
        if *ticks == seen {
            let _ = st.chief.changed.wait_timeout(ticks, WATCH_EVERY);
        }
    }
}

/// Ends the session of the Chief's terminal when it no longer runs (also when the watcher hasn't seen it yet).
fn tidy(st: &AppState) {
    let open = st.chief.open.lock().unwrap().as_ref().map(|o| o.terminal.clone());
    if let Some(id) = open && !running(st, &id) {
        finish(st, &id);
    }
}

/// Hersir quits (`terminal::end_all`, after every terminal ended): the Chief's terminal's session ends too.
pub fn ended(st: &AppState) {
    tidy(st);
}

/// The Chief's terminal `id` ended: its key works for no one any more (revoked, and its tree forgotten), its MCP config is
/// gone, and for Codex the chat keeps the session it wrote (else the one it continued).
fn finish(st: &AppState, id: &str) {
    let Some(o) = ({
        let mut open = st.chief.open.lock().unwrap();
        if open.as_ref().is_some_and(|o| o.terminal == id) { open.take() } else { None }
    }) else { return };
    give_back(st, &o.run, &o.token, o.config.as_deref());
    if o.kind == Kind::Codex {
        let lead = st.data_dir.join("lead");
        // a moment before it started: a file's time may be rounded down
        let wrote = o.account.as_deref().and_then(|a| command::codex_session_since(a, &lead, o.started - 2_000));
        if let Some(session) = wrote.or(o.resumed.clone()) {
            let totals = chat::get_thread(&st.db, &o.thread).map(|t| t.totals()).unwrap_or_default();
            if let Err(e) = chat::record_session_on(&st.db, &o.thread, &session, &o.cli_id, totals) {
                eprintln!("gizai: keeping the session of the Chief in the terminal failed: {e}");
            }
        }
    }
    (st.notify)(Note::RowsChanged("chat_threads"));
}

/// The key goes: revoked, its tree forgotten (`mcp::end_turn`), and its MCP config file removed.
fn give_back(st: &AppState, run: &str, token: &str, config: Option<&Path>) {
    let _ = tokens::revoke(&st.db, token);
    crate::mcp::end_turn(st, run);
    if let Some(p) = config {
        let _ = std::fs::remove_file(p);
    }
}

// ---- the commands, word for word as contract C2 names them: on `LOCAL` only (`remote::dispatch`) ----

/// Starts the CLI and its terminal (finding the CLI can start your login shell): off the main thread.
#[tauri::command]
pub async fn chief_terminal_open(st: State<'_, AppState>, cols: u16, rows: u16, runs_on: Option<String>, fresh: Option<bool>) -> R<Opened> {
    let st = st.inner().clone();
    tauri::async_runtime::spawn_blocking(move || open(&st, cols, rows, runs_on.as_deref(), fresh.unwrap_or(false))).await.map_err(|e| e.to_string())?
}

/// Off the main thread: it may make the chat.
#[tauri::command]
pub async fn chief_terminal_thread(st: State<'_, AppState>) -> R<ChiefThread> {
    let st = st.inner().clone();
    tauri::async_runtime::spawn_blocking(move || thread(&st)).await.map_err(|e| e.to_string())?
}
