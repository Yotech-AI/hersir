//! GA-407: the Chief in a terminal (`hersir chief`; contract C2, which cards 4 and 9 use word for word). The Chief's coding
//! CLI, Claude Code or Codex (its Runs on, or the one asked for), runs interactively in a Hersir terminal named "Chief"
//! (`gizai_agents::terminal`), in the Chief's own folder (`<data>/lead`), with the CLI's full tools: your own settings, MCP
//! servers, skills, slash commands and hooks, and the CLI's own permission prompts (`gizai_agents::chief_terminal` builds
//! its command line, with no flag that skips them). Hersir's tools come through the `hersir-mcp` shim as in a chat turn,
//! with a key of its own bound to the CLI's process tree (GA-266: `mcp::expect_turn`, `bind_turn`, `Terminals::tree`).
//! - Only a client on this computer opens it (`chief_terminal_open`, `chief_terminal_thread`: on `LOCAL`, contract C1); a
//!   Remote device gets `host_only`. From then on it is a terminal like any other: C1's `attach`, `terminal_input`,
//!   `terminal_resize`, `terminal_ack` and `detach`, shown in one place at a time, the window or a client, whichever
//!   attached last (GA-423, `attachedTo`; a session it opens shows in hersir-tui from the start, `Terminals::open_for`, so
//!   the window doesn't take it before the client attaches); `terminal_close` ends its session, and so does the CLI exiting
//!   (`terminals-changed` either way) and Hersir quitting (`terminal::end_all`).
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
use gizai_core::runs as core_runs;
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
    /// GA-408: the Chief (its actor id), whose chat run counts what the CLI used.
    chief: String,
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
    /// GA-408: Claude Code's too, where Hersir reads its transcript's tokens (`usage`).
    account: Option<PathBuf>,
    resumed: Option<String>,
    /// GA-408: Claude Code, started with Hersir's hook (`gizai_mcp::hook`): what the hook told Hersir so far.
    hook: Option<Hooked>,
    /// GA-408: what the CLI used so far, as it counts on the Usage page (`usage`, `count_usage`).
    usage: Used,
}

/// GA-408: what the hook told Hersir in the Chief's terminal on Claude Code.
#[derive(Default)]
struct Hooked {
    /// The hook asked once at least. Until then each call that acts waits for your Approve, as on Codex (GA-407): a CLI
    /// whose hooks don't run (your settings may turn them off) never gets the session's rule.
    heard: bool,
    /// The tool from outside Hersir the session used first, when it used one: for the rest of the session, also when it is
    /// continued (`MARKS`).
    marked: Option<String>,
    /// The CLI's sessions in this terminal: the one Hersir started or continued, and any the hook named since (`/clear`
    /// starts one). A mark counts for all of them.
    sessions: Vec<String>,
    /// The calls of Hersir's tools that act that the hook had Claude Code ask you about, in a marked session: the tool
    /// (without `mcp__gizai__`), its input, and when (ms). One runs once, within `ASKED_FOR_MS` (`each`).
    asked: Vec<(String, serde_json::Value, i64)>,
    /// The calls of Hersir's tools that act that the hook told Hersir about without asking you (the session wasn't marked,
    /// or on Auto): the tool and when (ms). One runs at once while the session isn't marked, once, within `ASKED_FOR_MS`
    /// (`each`): a call the hook didn't tell Hersir about (hooks turned off since, or one sent straight to Hersir's socket)
    /// waits for your Approve, as on Codex.
    seen: Vec<(String, i64)>,
}

/// GA-408: at most this many of the calls the hook told Hersir about are kept (`Hooked::asked`, `Hooked::seen`), the
/// newest.
const HEARD_KEPT: usize = 100;

/// Keeps the newest `HEARD_KEPT` of `calls`, oldest first.
fn keep_newest<T>(calls: &mut Vec<T>) {
    let over = calls.len().saturating_sub(HEARD_KEPT);
    calls.drain(..over);
}

/// GA-408: what the Chief's CLI in a terminal used so far, and the chat run that counts it (`count_usage`).
#[derive(Default)]
struct Used {
    /// The chat run that counts it on the Usage page and in the Chief's spend, made with the first use.
    run: Option<String>,
    /// The session's totals as the chat kept them when the terminal started (`chat::record_session_on`), for a session it
    /// continues: a CLI may count on from them. Zero for a new session.
    before: chat::Totals,
    /// What the CLI reports as the session's so far: Claude Code's cost (status line), its tokens (its transcript), Codex's
    /// tokens (its session log).
    now: chat::Totals,
    /// Where this terminal's own use starts (`before`, or zero when the CLI counted anew), fixed at its first report.
    base: Option<chat::Totals>,
    /// Claude Code's transcript, read as it grows.
    transcript: Option<gizai_agents::chief_terminal::TranscriptTokens>,
    /// Codex's session log, once found, and its session.
    log: Option<PathBuf>,
    session: Option<String>,
    /// When it was last counted (ms), and what was counted then.
    counted_at: i64,
    counted: chat::Totals,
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
    // GA-408: Claude Code gets Hersir's hook and status line (`--settings`), which find the key in its MCP config.
    let settings = config.as_deref().map(|c| command::claude_settings(&shim, c));
    let chief_cli = ChiefCli {
        kind: spec.kind, session: session.clone(), model: chief.model.clone().filter(|_| same_kind), effort: chief.effort.clone().filter(|_| same_kind),
        system_prompt: system_prompt(st, &chief, &cli.name), mcp_config: config.clone(), settings,
        shim: (spec.kind == Kind::Codex).then(|| shim.clone()), folders: folders(st, &chief),
    };
    // GA-408: the hook's state: a session it continues is marked when it was (its context still has what it read); a new
    // one, also after fresh, isn't.
    let hook = (spec.kind == Kind::ClaudeCode).then(|| {
        let sessions: Vec<String> = match &session { Session::Resume(s) | Session::New(Some(s)) => vec![s.clone()], Session::New(None) => vec![] };
        let marked = match &session { Session::Resume(s) => marked_before(st, s), Session::New(_) => None };
        Hooked { sessions, marked, ..Hooked::default() }
    });
    // What it used so far counts from here: for a session it continues, from the totals the chat kept for it, and for Claude
    // Code from the transcript's end as it is now.
    let usage = Used {
        before: match &session { Session::Resume(_) => thread.totals(), Session::New(_) => chat::Totals::default() },
        transcript: (spec.kind == Kind::ClaudeCode).then(|| {
            let at = match (&session, account.as_deref()) {
                (Session::Resume(s), Some(a)) => command::claude_session_file(a, s).and_then(|p| std::fs::metadata(p).ok()).map(|m| m.len()).unwrap_or(0),
                _ => 0,
            };
            gizai_agents::chief_terminal::TranscriptTokens::from(at)
        }),
        ..Used::default()
    };
    let (program, mut args) = command::program(&spec.bin);
    args.extend(chief_cli.args().into_iter().map(OsString::from));
    let start = Start {
        folder: lead.display().to_string(), folder_path: shown(&lead), folder_name: NAME.into(), task_id: None, program, args,
        env: environment(st, &spec.env, spec.kind, &token), cols, rows, name: Some(NAME.into()),
    };
    let started = ids::now_ms();
    // GA-423: only hersir-tui opens it, and attaches next: it shows there from the start
    let session_view = match st.terminals.open_for(start, changed(st), terminal::Place::HersirTui) {
        Ok(s) => s,
        Err(e) => {
            give_back(st, &run, &token, config.as_deref());
            return Err(e);
        }
    };
    let id = session_view.id.clone();
    let tree = st.terminals.tree(&id);
    *st.chief.open.lock().unwrap() = Some(Open {
        terminal: id.clone(), thread: thread_id.clone(), chief: chief.actor_id.clone(), cli_id: cli.id.clone(), cli_name: cli.name.clone(), kind: spec.kind, run: run.clone(),
        token, config, started, account,
        resumed: match &session { Session::Resume(s) => Some(s.clone()), Session::New(_) => None },
        hook, usage,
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

/// The folders the Chief may read in the terminal: its copies of the code as one folder, `<data dir>/code` (`code::root`),
/// read only, first and only when there is a copy; then its own folders (agent form → Folders), each as it is set there.
/// GA-428: Claude Code asks about each added folder it doesn't trust yet, so one folder for every copy (today's and later
/// ones) makes one prompt, not one per copy; the window's chat, whose turns show no prompts, keeps one `--add-dir` per
/// copy (`chat::lead_dirs`). An own folder that is the code root or lies inside it gets no entry of its own, so the
/// copies stay read only: compared as paths, folder by folder (`Path::starts_with`), also with the code root as it is
/// on disk, as the own folders are (links followed, `folders::for_run`).
fn folders(st: &AppState, chief: &Member) -> Vec<RunFolder> {
    let root = crate::code::root(st);
    let real = gizai_core::folders::on_disk(&root);
    let in_root = |p: &Path| p.starts_with(&root) || real.as_deref().is_some_and(|r| p.starts_with(r));
    let mut list: Vec<RunFolder> = vec![];
    if !crate::code::dirs(st).is_empty() {
        list.push(RunFolder { path: root.display().to_string(), change: false });
    }
    for f in crate::folders::lead_folders(st, chief) {
        if !in_root(Path::new(&f.path)) && !list.iter().any(|d| Path::new(&d.path) == Path::new(&f.path)) {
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
        // GA-408: what Codex used so far, from its session log (Claude Code's status line reports its own)
        if let Some(o) = st.chief.open.lock().unwrap().as_mut().filter(|o| o.terminal == id && o.kind == Kind::Codex) {
            count_usage(&st, o, false);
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
    let Some(mut o) = ({
        let mut open = st.chief.open.lock().unwrap();
        if open.as_ref().is_some_and(|o| o.terminal == id) { open.take() } else { None }
    }) else { return };
    give_back(st, &o.run, &o.token, o.config.as_deref());
    // GA-408: what it used, counted once more as it ends
    count_usage(st, &mut o, true);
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

// ---- GA-408: the hook on Claude Code, the session's rule, and what the CLI used ----

/// GA-408: how long after the hook had Claude Code ask you about a call of Hersir's tools that acts that call may run (ms):
/// 10 minutes, once.
pub const ASKED_FOR_MS: i64 = 10 * 60 * 1000;

/// GA-408: the setting that keeps the sessions of the Chief's Claude Code that used a tool from outside Hersir, each with
/// the first such tool (`[[session, tool], …]`, newest last, at most `MARKS_KEPT`): a session continued later is still
/// marked, as its context still has what that tool returned.
pub const MARKS: &str = "chief_terminal_marks";

const MARKS_KEPT: usize = 200;

/// GA-408: how often what the CLI used is counted while it runs, at most (ms): its status line reports far more often.
const COUNT_EVERY_MS: i64 = 5_000;

/// GA-408: what Claude Code's prompt says for a call of Hersir's tools that acts after the session used `tool`, a tool from
/// outside Hersir (`chat::outside_label` puts it in words), word for word as the card has it.
pub fn ask_reason(tool: &str) -> String {
    format!("This session used {}, a tool from outside Hersir: OK this call yourself.", crate::chat::outside_label(tool))
}

/// A session id as the CLIs write them (letters, digits and `-`).
fn session_id_ok(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn marks(st: &AppState) -> Vec<(String, String)> {
    gizai_core::settings::get::<Vec<(String, String)>>(&st.db, MARKS).ok().flatten().unwrap_or_default()
}

/// The tool from outside Hersir the session `id` used first, when it used one before.
fn marked_before(st: &AppState, id: &str) -> Option<String> {
    marks(st).into_iter().find(|(s, _)| s == id).map(|(_, t)| t)
}

/// Keeps the sessions `ids` as having used `tool` (one marked before keeps its own first tool).
fn keep_marks(st: &AppState, ids: &[String], tool: &str) {
    let mut all = marks(st);
    let before = all.len();
    for id in ids.iter().filter(|id| session_id_ok(id)) {
        if !all.iter().any(|(s, _)| s == id) {
            all.push((id.clone(), tool.to_string()));
        }
    }
    if all.len() == before {
        return;
    }
    let over = all.len().saturating_sub(MARKS_KEPT);
    all.drain(..over);
    if let Err(e) = gizai_core::settings::set(&st.db, MARKS, &all) {
        eprintln!("gizai: keeping that the Chief's terminal session used a tool from outside Hersir failed: {e}");
    }
}

/// GA-408: the session used `tool`, a tool from outside Hersir: the chat of the Chief in the terminal is marked with it (its
/// first such tool stays, `chat::mark_outside`) and gets the chat's usual note, once for each session that is marked; with
/// the Chief's tools from outside Hersir on Auto (GA-418) it is marked without a note. With chat-changed, as C2 has it.
fn mark_thread(st: &AppState, thread: &str, tool: &str, auto: bool) {
    if let Err(e) = chat::mark_outside(&st.db, thread, tool) {
        eprintln!("gizai: marking the chat of the Chief in the terminal as having used {tool} failed: {e}");
    }
    let _ = crate::chat::used_outside(st, thread);
    if !auto {
        crate::chat::note(st, thread, &crate::chat::outside_note(tool), json!({"kind": crate::chat::OUTSIDE_NOTE, "tool": tool}));
    }
    (st.notify)(Note::RowsChanged("chat_threads"));
    (st.notify)(Note::ChatChanged);
}

/// GA-408: the hook's question before the Chief's Claude Code uses a tool (`chat::hook_answer`), asked with the key of the
/// terminal's run `run`; anything else (another key, a terminal on Codex, one that ended) gets no decision. By Hersir's chat
/// rule (`chat::marks_chat`, with the Chief's sources on Allow by their names, `mcp_servers::trusted_all`):
/// - a tool from outside Hersir that isn't on Allow marks the session (for good, `MARKS`) and the chat (with its usual
///   note, `mark_thread`): no decision, so the CLI's own rules and prompts apply;
/// - a call of Hersir's tools that acts, in a marked session: `ask` with `ask_reason`, and Hersir notes the call (tool and
///   input) as asked, so it runs once if you say yes (`each`);
/// - one in a session that isn't marked: no decision, and Hersir notes it as seen, so it runs at once (`each`);
/// - anything else (Read, Glob and Grep, a source on Allow, Hersir's tools that read): no decision.
///
/// Never allow, never deny. GA-418: with the Chief's tools from outside Hersir on Auto it never asks, and a tool from outside
/// Hersir still marks the session, without a note, so it counts once that is back on Ask for my OK. The first question
/// tells Hersir the hook runs (`Hooked::heard`).
pub fn hook(st: &AppState, run: &str, q: &gizai_mcp::hook::Question) -> gizai_mcp::hook::Decision {
    use gizai_mcp::hook::{Decision, hersir_tool, reads_only};
    let auto = crate::chat::outside_auto(st);
    let trusted = gizai_core::team::chat_agent(&st.db).ok().flatten()
        .map(|chief| crate::chat::Trusted { servers: crate::mcp_servers::trusted_all(st, &chief), web: chief.cli_tools.web_trusted })
        .unwrap_or_default();
    let now = ids::now_ms();
    // What to keep once the terminal is let go of: sessions to keep marked, and the chat to mark.
    let mut keep: Option<(Vec<String>, String)> = None;
    let mut newly: Option<String> = None;
    let decision = {
        let mut open = st.chief.open.lock().unwrap();
        let Some(o) = open.as_mut().filter(|o| o.run == run) else { return Decision::None };
        let thread = o.thread.clone();
        let Some(h) = o.hook.as_mut() else { return Decision::None };
        h.heard = true;
        // A session the hook names for the first time (`/clear` starts one): in a marked terminal it is marked too; one
        // marked before (`/resume` in the CLI) marks the terminal.
        if session_id_ok(&q.session) && !h.sessions.contains(&q.session) {
            h.sessions.push(q.session.clone());
            match &h.marked {
                Some(t) => keep = Some((vec![q.session.clone()], t.clone())),
                None => h.marked = marked_before(st, &q.session),
            }
        }
        if crate::chat::marks_chat(&q.tool, &trusted) {
            if h.marked.is_none() {
                h.marked = Some(q.tool.clone());
                keep = Some((h.sessions.clone(), q.tool.clone()));
                newly = Some(thread);
            }
            Decision::None
        } else if let Some(name) = hersir_tool(&q.tool).filter(|n| !reads_only(n)) {
            match h.marked.clone().filter(|_| !auto) {
                // a marked session: Claude Code's prompt asks you, and the call may run once you said yes
                Some(first) => {
                    h.asked.retain(|(t, i, at)| now - at < ASKED_FOR_MS && !(t == name && *i == q.input));
                    h.asked.push((name.to_string(), q.input.clone(), now));
                    keep_newest(&mut h.asked);
                    Decision::Ask(ask_reason(&first))
                }
                // the hook saw the call: it may run at once while the session isn't marked
                None => {
                    h.seen.retain(|(_, at)| now - at < ASKED_FOR_MS);
                    h.seen.push((name.to_string(), now));
                    keep_newest(&mut h.seen);
                    Decision::None
                }
            }
        } else {
            Decision::None
        }
    };
    if let Some((ids, tool)) = &keep {
        keep_marks(st, ids, tool);
        if let Some(thread) = &newly {
            mark_thread(st, thread, tool, auto);
        }
    }
    decision
}

/// GA-408: the rule for a call of Hersir's tools that acts, `name` with `args`, over MCP in the chat `thread_id`
/// (`chat::approve_each`):
/// - any chat but the Chief in the terminal's, and that one with the Chief's tools from outside Hersir on Auto (GA-418):
///   the chat's own rules (`Each::Chat`);
/// - no hook (Codex), or one that hasn't asked yet (Claude Code whose hooks don't run): it waits for your Approve, as each
///   call that acts there does (GA-407, `Each::Waits`);
/// - the session used no tool from outside Hersir: it runs at once (`Each::Run`) when the hook told Hersir about a call of
///   this tool in the last 10 minutes (`ASKED_FOR_MS`), once, as Claude Code's hook does right before each call; one the
///   hook didn't tell Hersir about (hooks turned off since, one sent straight to Hersir's socket) waits as on Codex;
/// - it did: it runs when the hook had Claude Code ask you about this same call (same tool, same input) in the last 10
///   minutes, once, so you said yes there; any other (the same call a second time, one asked longer ago, one sent
///   straight to Hersir's socket) waits for your Approve (`Each::Outside`).
pub(crate) fn each(st: &AppState, thread_id: &str, name: &str, args: &serde_json::Map<String, serde_json::Value>) -> crate::chat::Each {
    use crate::chat::Each;
    if !approves_each(st, thread_id) || crate::chat::outside_auto(st) {
        return Each::Chat;
    }
    let now = ids::now_ms();
    let mut open = st.chief.open.lock().unwrap();
    let Some(h) = open.as_mut().filter(|o| o.thread == thread_id).and_then(|o| o.hook.as_mut()).filter(|h| h.heard) else {
        return Each::Waits(TERMINAL_TOOLS);
    };
    let Some(tool) = h.marked.clone() else {
        return match h.seen.iter().position(|(t, at)| t == name && now - at < ASKED_FOR_MS) {
            Some(at) => {
                h.seen.remove(at);
                Each::Run
            }
            None => Each::Waits(TERMINAL_TOOLS),
        };
    };
    let same = |input: &serde_json::Value| input.as_object().map_or(input.is_null() && args.is_empty(), |i| i == args);
    match h.asked.iter().position(|(t, i, at)| t == name && now - at < ASKED_FOR_MS && same(i)) {
        Some(at) => {
            h.asked.remove(at);
            Each::Run
        }
        None => Each::Outside(tool),
    }
}

/// GA-408: the status line's report for the terminal's run `run` (`chat::hook_answer`): the session's cost so far, counted
/// (`count_usage`) at most every `COUNT_EVERY_MS`.
pub fn usage(st: &AppState, run: &str, u: &gizai_mcp::status::Usage) {
    let mut open = st.chief.open.lock().unwrap();
    let Some(o) = open.as_mut().filter(|o| o.run == run && o.kind == Kind::ClaudeCode) else { return };
    if let Some(c) = u.cost_usd {
        o.usage.now.cost_usd_micros = (c * 1_000_000.0).round() as i64;
    }
    count_usage(st, o, false);
}

/// One total of what this terminal's CLI used: `now` from `base` on, or all of `now` when the CLI counted anew below it.
fn own_part(base: i64, now: i64) -> i64 {
    if now >= base { now - base } else { now }
}

/// Where a terminal's own use starts, by its first report `now`: the session's totals from before (`before`) for each one
/// the CLI counted on from, else zero.
fn base_of(before: chat::Totals, now: chat::Totals) -> chat::Totals {
    let one = |b: i64, n: i64| if b > 0 && n >= b { b } else { 0 };
    chat::Totals { cost_usd_micros: one(before.cost_usd_micros, now.cost_usd_micros), input_tokens: one(before.input_tokens, now.input_tokens),
                   output_tokens: one(before.output_tokens, now.output_tokens) }
}

/// GA-408: counts what the Chief's CLI in this terminal used so far (`last`: as it ends, else at most every
/// `COUNT_EVERY_MS`): Claude Code's cost from its status line and its tokens from its transcript; Codex's tokens from its
/// session log (Codex reports no cost). It counts as a chat run of the Chief's in its chat, made with the first use
/// (`runs::set_chat_usage`): on the Usage page and in the Chief's spend, as its chat turns. The chat keeps the session's
/// totals, from which a session continued later counts on.
fn count_usage(st: &AppState, o: &mut Open, last: bool) {
    let now_ms = ids::now_ms();
    if !last && now_ms - o.usage.counted_at < COUNT_EVERY_MS {
        return;
    }
    o.usage.counted_at = now_ms;
    let session = match o.kind {
        Kind::ClaudeCode => o.hook.as_ref().and_then(|h| h.sessions.first().cloned()),
        _ => o.usage.session.clone().or_else(|| o.resumed.clone()).or_else(|| {
            // a moment before it started: a file's time may be rounded down
            let lead = st.data_dir.join("lead");
            o.account.as_deref().and_then(|a| command::codex_session_since(a, &lead, o.started - 2_000))
        }),
    };
    o.usage.session = session.clone();
    let u = &mut o.usage;
    let own = match o.kind {
        Kind::ClaudeCode => {
            if let (Some(a), Some(s), Some(t)) = (o.account.as_deref(), session.as_deref(), u.transcript.as_mut())
                && let Some(p) = command::claude_session_file(a, s)
            {
                t.read(&p);
            }
            let (input, output) = u.transcript.as_ref().map(|t| t.totals()).unwrap_or((0, 0));
            let base = *u.base.get_or_insert_with(|| base_of(u.before, u.now));
            chat::Totals { cost_usd_micros: own_part(base.cost_usd_micros, u.now.cost_usd_micros), input_tokens: input, output_tokens: output }
        }
        Kind::Codex => {
            if u.log.is_none() {
                u.log = o.account.as_deref().zip(session.as_deref()).and_then(|(a, s)| gizai_core::limits::codex_log_path(a, s));
            }
            match u.log.as_deref().and_then(command::codex_tokens) {
                Some((input, output)) => {
                    u.now = chat::Totals { cost_usd_micros: 0, input_tokens: input, output_tokens: output };
                    let base = *u.base.get_or_insert_with(|| base_of(u.before, u.now));
                    chat::Totals { cost_usd_micros: 0, input_tokens: own_part(base.input_tokens, input), output_tokens: own_part(base.output_tokens, output) }
                }
                None => u.counted,
            }
        }
        _ => return,
    };
    if own == u.counted && !(last && u.run.is_some()) {
        return;
    }
    if u.run.is_none() && own != chat::Totals::default() {
        let made = core_runs::create_chat_on(&st.db, &o.chief, &o.thread, Some(&o.cli_id), session.as_deref().unwrap_or_default(),
                                             &st.data_dir.join("lead").display().to_string(), "")
            .and_then(|r| core_runs::finish_chat(&st.db, &r, "succeeded", 0, 0, 0, None).map(|_| r));
        match made {
            Ok(r) => u.run = Some(r),
            Err(e) => eprintln!("gizai: counting what the Chief's terminal used failed: {e}"),
        }
    }
    let Some(r) = u.run.clone() else { return };
    if let Err(e) = core_runs::set_chat_usage(&st.db, &r, own.cost_usd_micros, own.input_tokens, own.output_tokens) {
        eprintln!("gizai: counting what the Chief's terminal used failed: {e}");
        return;
    }
    u.counted = own;
    // The session's totals, for a session continued later: what was before this terminal and what it used.
    let base = u.base.unwrap_or_default();
    let kept = chat::Totals { cost_usd_micros: base.cost_usd_micros + own.cost_usd_micros, input_tokens: base.input_tokens.max(u.before.input_tokens) + own.input_tokens,
                              output_tokens: base.output_tokens.max(u.before.output_tokens) + own.output_tokens };
    if let Some(s) = session.as_deref()
        && let Err(e) = chat::record_session_on(&st.db, &o.thread, s, &o.cli_id, kept)
    {
        eprintln!("gizai: keeping the session of the Chief in the terminal failed: {e}");
    }
    (st.notify)(Note::RowsChanged("runs"));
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
