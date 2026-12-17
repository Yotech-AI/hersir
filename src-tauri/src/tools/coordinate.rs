//! HT-45: the Chief hands a project's work to that project's Coordinator (`hand_to_coordinator`) and goes on chatting. The
//! request goes to the Coordinator's own thread as a message from the Chief (`coordinator::send_from_main`), where it starts a
//! turn or waits in the queue, and the call returns at once. The Coordinator's answer comes into the main chat by itself when
//! that turn ends, with the blocks its turn made (`chat::hand_back`). Only the Chief's chat turns are offered it
//! (`GizaiTools::list`), and HT-72 the turns of the Chief's heartbeat (`super::heartbeat`); a Coordinator, a Coordinator's board
//! check, a question's run and Claude Desktop are refused it (`refused`).
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::{Args, Cx, PROJECT, ToolDef, resolve, tool};

/// The tool's name.
pub const HAND_TO_COORDINATOR: &str = "hand_to_coordinator";

/// The tool's description, for the Chief.
const DESCRIPTION: &str = "Hands a request for one project to that project's Coordinator, who does the work behind it with Hersir's tools \
    (cards, runs, merges) in its own thread. Returns at once: don't wait for it. The Coordinator's answer comes into this chat by \
    itself, with the cards it made and its pull requests. Give it the request in full: what the user said and what you know. A second \
    request for a project whose Coordinator is still working waits, and goes after it.";

/// The tool's definition, in the catalog (`catalog`).
pub(crate) fn def() -> ToolDef {
    tool(HAND_TO_COORDINATOR, DESCRIPTION,
         &[PROJECT, ("request_md", "string", "The request in full (Markdown): what the user said, and what you know that the Coordinator needs"),
           ("files", "string[]", "Optional: the paths of files the user added to their message, as you read them. The Coordinator may read and attach them")],
         &["project", "request_md"])
}

/// The line the call returns with, word for word as the card has it.
pub fn handed_line(key: &str) -> String {
    format!("{key}'s Coordinator has it. Its answer comes into this chat by itself: tell the user in a sentence what you handed on, and don't \
             wait for it.")
}

/// Why a call that isn't from the Chief's chat turn can't hand work on: a board check, a question's run, Claude Desktop (no
/// chat in Hersir) or a call over MCP for no chat. A Coordinator's is refused before this (`coordinated::CHIEFS`).
pub const NOT_HERE: &str = "hand_to_coordinator works only in the Chief's chat in Hersir: there the Coordinator's answer comes in by itself.";

/// Whether the call `cx` may hand work on: one from the Chief's chat turn in the main chat (or one Hersir makes itself, which
/// names no chat: the main chat then). HT-72: also one from a turn of the Chief's heartbeat (`super::heartbeat`): the
/// Coordinator's answer comes into the main chat. Else why not (`NOT_HERE`).
fn main_chat_of(cx: &Cx) -> Result<Option<String>, String> {
    if cx.desktop == super::Desktop::Itself {
        return Err(NOT_HERE.into());
    }
    if cx.check.is_some() {
        // A Coordinator's board check is refused before this (`coordinated::CHIEFS`)
        if cx.thread.is_some() || !super::heartbeat(cx.st, cx.check, None) {
            return Err(NOT_HERE.into());
        }
        return gizai_core::chat::main_thread_id(cx.db()).map_err(|e| e.to_string());
    }
    let main = gizai_core::chat::main_thread_id(cx.db()).map_err(|e| e.to_string())?;
    match cx.thread {
        Some(t) if main.as_deref() == Some(t) => Ok(main),
        Some(_) => Err(NOT_HERE.into()),
        // Over MCP a call names its chat (`call_scoped` refuses one for no chat that acts); only Hersir's own call names none.
        None => Ok(main),
    }
}

/// hand_to_coordinator: `request_md` (and the `files` it carries) goes to the Coordinator of `project` as a message from the
/// Chief ("From the Chief:"), which starts its turn in its own thread or waits there while a turn runs. Returns at once with
/// `{"handed": "<KEY>", "thread": "<id>", "queued": <bool>}` and the line for the Chief (`handed_line`). HT-18: from an
/// answer that used a tool from outside Hersir, the request carries that tool (`coordinator::HANDED_OUTSIDE`), so the
/// Coordinator's answer to it starts marked with it, as the request may carry what the tool returned: what the Coordinator
/// does in that answer waits for the user's Approve. Its next answer starts clean; its thread carries no mark.
pub(crate) async fn hand_to_coordinator(cx: &Cx<'_>, a: &Args) -> Result<Value, String> {
    let main = main_chat_of(cx)?;
    let project = resolve::project(cx, &a.req("project")?)?;
    let request = a.req("request_md")?;
    let files = handed_files(cx, main.as_deref(), &a.list("files").unwrap_or_default())?;
    // The tool from outside Hersir this answer used before this call; with Auto nothing waits for it, but the Coordinator's
    // answer still starts marked with it, so the rest of it waits once Auto is off again.
    let outside = cx.outside(HAND_TO_COORDINATOR, a).await?;
    let mark = if outside.is_none() && crate::chat::outside_auto(cx.st) { cx.marked() } else { outside };
    let body = request_text(&request, &files);
    let carried = mark.map(|tool| json!({ (gizai_core::coordinator::HANDED_OUTSIDE): tool }));
    // HT-23: the pick sent with the request for this project goes along: the cards the Coordinator makes in its turn on it
    // run on that line, and those of its next turn don't
    let pick = cx.turn_pick(&project.id);
    let picks: std::collections::HashMap<String, gizai_core::runs_on::RunsOn> = pick.iter().map(|l| (project.id.clone(), l.clone())).collect();
    let carried = gizai_core::runs_on::with_picks(carried, &picks);
    let meta = gizai_core::coordinator::handed_meta(&files, carried.as_ref());
    let sent = crate::coordinator::send_from_main(cx.st, &project.id, &body, cx.actor, &meta).await?;
    let mut out = json!({"handed": project.key, "thread": sent.thread_id, "queued": sent.queued, "note": handed_line(&project.key)});
    if let Some(line) = pick {
        out["runs_on"] = json!(line);
    }
    Ok(out)
}

/// The message the Coordinator gets: "From the Chief:", the request, and the files it may read and attach, a path each.
fn request_text(request: &str, files: &[String]) -> String {
    let mut text = format!("From the Chief:\n\n{}", request.trim());
    if !files.is_empty() {
        text.push_str("\n\n(Files the user added to their message, which you may read and attach:)");
        for f in files {
            text.push_str(&format!("\n- {f}"));
        }
    }
    text
}

/// The files a hand-over carries (`files`), each checked to be one the user added to a message in the main chat `main`, as the
/// Chief reads it: its copy in the Chief's folder (`chat::lead_file_path`) or that copy's readable copy beside it, which share
/// a folder of their own. Never another file on the disk (keys, credentials): the Coordinator may attach what it carries.
/// Each as its full path; refused, naming it, when one isn't such a file.
fn handed_files(cx: &Cx, main: Option<&str>, refs: &[String]) -> Result<Vec<String>, String> {
    if refs.is_empty() {
        return Ok(vec![]);
    }
    let folders: Vec<PathBuf> = main.map(|t| gizai_core::chat::thread_files(cx.db(), t).unwrap_or_default()).unwrap_or_default().iter()
        .filter_map(|f| crate::chat::lead_file_path(cx.st, f).canonicalize().ok()?.parent().map(Path::to_path_buf))
        .collect();
    let mut out: Vec<String> = vec![];
    for raw in refs {
        let path = match raw.strip_prefix("~/") {
            Some(rest) => PathBuf::from(gizai_core::clis::home()).join(rest),
            None => PathBuf::from(raw),
        };
        let real = path.canonicalize().ok().filter(|p| p.is_file());
        let added = real.as_ref().is_some_and(|p| p.parent().is_some_and(|dir| folders.iter().any(|f| f == dir)));
        let Some(real) = real.filter(|_| added) else {
            return Err(format!("{raw} isn't a file the user added to a message in this chat: files takes only those, by the path you read \
                                them at. Nothing was handed on."));
        };
        let real = real.to_string_lossy().to_string();
        if !out.contains(&real) {
            out.push(real);
        }
    }
    Ok(out)
}
