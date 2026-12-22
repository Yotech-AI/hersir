//! Chat with the Chief: threads (one Claude Code session each, on the coding CLI the chat runs on), their messages,
//! what the Chief asks you in the main chat and waits for (its items, HT-7), and the messages that wait while the Chief
//! answers (the queue). A turn's process, stream and tools live in the app; this is only the record, and the hand-over a new
//! session gets.
use rusqlite::OptionalExtension;
use std::collections::HashMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::db::{Db, Writer};
use crate::files::{self, Blob};
use crate::model::FileRow;
use crate::{Error, Result, ids, util};

/// The files of a chat message, and of a queued one (under the id it keeps when it goes), belong to a `chat_message`.
const FILE_OWNER: &str = "chat_message";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatThread {
    pub id: String,
    pub agent_id: String,
    pub title: String,
    pub session_id: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    /// The Claude session's cumulative totals after its last turn.
    pub cost_usd_micros: i64,
    pub input_tokens: i64,
    pub output_tokens: i64,
    /// Who started it: you, or the Chief during a board check.
    pub created_by: Option<String>,
    /// A chat the Chief started: question | approval. None: your own chat.
    pub kind: Option<String>,
    /// The cards a Chief chat is about (ids), and their identifiers.
    pub task_ids: Vec<String>,
    pub tasks: Vec<String>,
    /// You sent a message in it.
    pub answered_at: Option<i64>,
    /// You dismissed it in the Inbox.
    pub dismissed_at: Option<i64>,
    /// A Chief chat that still waits for you: it is in the Inbox.
    pub waiting: bool,
    /// The chat's own Runs on (a coding CLI's id); None: it follows the Chief's (agent form → Runs on).
    pub cli: Option<String>,
    /// The coding CLI whose account holds `session_id`: another one can't resume it.
    pub session_cli: Option<String>,
    /// GA-102: the Chief's calls that wait for your approval in it (`pending`). While there are any, the chat waits
    /// for you in the Inbox, whoever started it.
    pub pending_actions: i64,
    /// GA-398: the newest of your messages and the Chief's that has text, `user` or `agent`, and its first
    /// 300 characters as written (Markdown for the Chief's): the phone's chats list shows it under the title.
    /// None: no message with text yet.
    pub last_role: Option<String>,
    pub last_text: Option<String>,
}

impl ChatThread {
    pub fn totals(&self) -> Totals {
        Totals { cost_usd_micros: self.cost_usd_micros, input_tokens: self.input_tokens, output_tokens: self.output_tokens }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub id: String,
    pub thread_id: String,
    /// user | agent | tool | system
    pub role: String,
    pub author_id: Option<String>,
    pub author_name: Option<String>,
    pub body_md: Option<String>,
    pub run_id: Option<String>,
    pub tool_name: Option<String>,
    /// For tool messages: `{id, input, result?, isError?}`.
    pub tool: Option<Value>,
    pub created_at: i64,
    /// For some system notes, what the Chat page offers with them: `{kind: "switch", cli, cliName}` where the chat moved to
    /// another coding CLI, `{kind: "limit", cli, cliName, limit, resets?, messageIds}` where an answer hit a usage limit.
    /// GA-351: for a message of yours that came from Claude Desktop (its ask_chief), `{from: "claude-desktop"}` (`desktop_meta`).
    /// HT-7: for a message of yours that answers an item, `{answers: "<the item's id>"}` (`answer_meta`).
    pub meta: Option<Value>,
    /// The files you added to the message (the + button or a drop on the Chat page), in the order they were added.
    pub files: Vec<FileRow>,
    /// HT-7: what the Chief asks you with the message, when it is an item (`add_item`). Left out of the JSON of any other.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<Ask>,
}

/// HT-7: what makes a message of the Chief's an item: it asks you something, in the main chat, and waits for you until you
/// answer or dismiss it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ask {
    /// question | approval
    pub kind: String,
    pub title: String,
    /// The cards it is about (ids), and their identifiers.
    pub task_ids: Vec<String>,
    pub tasks: Vec<String>,
    /// Its ready answers (at most `ANSWERS_MAX`): a click sends one as it is written here.
    pub answers: Vec<String>,
    /// You sent a message that answers it, or one waits in the chat's queue.
    pub answered_at: Option<i64>,
    /// You dismissed it, or a newer item on its cards took its place (`add_item`), or the one who asked closed it (`close_item`).
    pub dismissed_at: Option<i64>,
    /// It waits for you: neither answered nor dismissed.
    pub waiting: bool,
    /// HT-81: the ready answer the one who asked marked as its recommendation, 1 for the first; None when none.
    pub recommended: Option<i64>,
    /// HT-81: the one who asked closed it, as it no longer mattered (`close_item`): who, by name, and why. It has `dismissed_at`
    /// then too; one you dismissed has None here.
    pub closed: Option<Closed>,
    /// Chief questions (tickets/chief-questions.md): what it asks when that is more than plain answers (a line under them, a
    /// preview, several picks, several questions), kept in its meta (`QUESTIONS`). Empty for a plain ask, which `answers` and
    /// `recommended` say; else those are its first question's.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub questions: Vec<Question>,
}

/// Chief questions: one question of an ask. `question`: its words, empty in an ask with one question (its title and text ask
/// it); its ready answers; the one recommended, 1 for the first; and whether you may pick more than one (`multiple`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    #[serde(default)]
    pub question: String,
    #[serde(default)]
    pub answers: Vec<Answer>,
    #[serde(default)]
    pub recommended: Option<i64>,
    #[serde(default)]
    pub multiple: bool,
}

/// Chief questions: one ready answer. Its row shows `label` and sends it as written; `description` is one line under it on
/// what it means; `preview` (Markdown) shows beside the answers while you look at this one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
}

/// HT-81: who closed an ask with close_ask (`close_item`), by name, like "HT Coordinator", and why, in one short sentence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Closed {
    pub by: String,
    pub reason: String,
}

impl Ask {
    /// The item in words: `a question about KADE-1, KADE-2, "Which plan?"`, or `an approval for KADE-1, "Merge it?"`; without its
    /// cards when it has none.
    pub fn named(&self) -> String {
        let (what, on) = if self.kind == "approval" { ("an approval", "for") } else { ("a question", "about") };
        let cards = if self.tasks.is_empty() { String::new() } else { format!(" {on} {}", self.tasks.join(", ")) };
        format!("{what}{cards}, \"{}\"", self.title)
    }
}

/// HT-7: an item on its own (`waiting_items`): the message that asks, as the Inbox and the chat list it. Its JSON is flat:
/// `{id, threadId, bodyMd, createdAt, kind, title, taskIds, tasks, answers, answeredAt, dismissedAt, waiting, recommended, closed,
/// answer}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatItem {
    /// The message's id.
    pub id: String,
    pub thread_id: String,
    pub body_md: String,
    pub created_at: i64,
    #[serde(flatten)]
    pub ask: Ask,
    /// HT-81: the first line of your message that answered it, at most `ANSWER_MAX` characters; None while none did. Only
    /// `item` (one item by its id) looks it up: what waits has none, and a list leaves it None.
    pub answer: Option<String>,
}

impl ChatMessage {
    /// HT-7: the message as an item; None for one that asks nothing.
    pub fn as_item(&self) -> Option<ChatItem> {
        let ask = self.item.clone()?;
        Some(ChatItem { id: self.id.clone(), thread_id: self.thread_id.clone(), body_md: self.body_md.clone().unwrap_or_default(), created_at: self.created_at,
                        ask, answer: None })
    }
}

#[derive(Debug, Clone, Default)]
pub struct NewMessage {
    pub thread_id: String,
    pub role: String,
    pub author_id: Option<String>,
    pub body_md: Option<String>,
    pub run_id: Option<String>,
    pub tool_name: Option<String>,
    pub tool: Option<Value>,
    pub meta: Option<Value>,
    /// Its id; None: a new one. A queued message keeps its id when it goes, and with it its files.
    pub id: Option<String>,
    /// Files stored already (`files::store`) that the message carries.
    pub files: Vec<Blob>,
}

/// Cost (µ$) and tokens.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Totals {
    pub cost_usd_micros: i64,
    pub input_tokens: i64,
    pub output_tokens: i64,
}

/// What one turn cost, from the session's cumulative totals before and after it, each on its own: a total that is
/// less than before was started anew (or isn't reported cumulatively), and then the turn cost what it reports. A failed
/// resumed turn often reports its cumulative cost without its tokens: its cost is still only the difference, not the
/// whole session's again.
pub fn turn_cost(prev: Totals, now: Totals) -> Totals {
    let one = |p: i64, n: i64| if n < p { n } else { n - p };
    Totals {
        cost_usd_micros: one(prev.cost_usd_micros, now.cost_usd_micros),
        input_tokens: one(prev.input_tokens, now.input_tokens),
        output_tokens: one(prev.output_tokens, now.output_tokens),
    }
}

/// HT-101: what one turn of a CLI that speaks ACP cost, and the session's totals after it. ACP gives the answer's own
/// tokens (the prompt's `usage`) and the session's cost so far (`usage_update`): the tokens add up, the cost is counted
/// as Claude Code's is.
pub fn acp_turn_cost(prev: Totals, now: Totals) -> (Totals, Totals) {
    let own = Totals { cost_usd_micros: turn_cost(prev, now).cost_usd_micros, input_tokens: now.input_tokens, output_tokens: now.output_tokens };
    let session = Totals { cost_usd_micros: now.cost_usd_micros.max(prev.cost_usd_micros), input_tokens: prev.input_tokens + now.input_tokens,
                           output_tokens: prev.output_tokens + now.output_tokens };
    (own, session)
}

impl Totals {
    /// Each total at least as high as in `other`: a resumed session's totals only grow, so a total it didn't report
    /// (a failed turn without its tokens) keeps the earlier one.
    pub fn at_least(self, other: Totals) -> Totals {
        Totals { cost_usd_micros: self.cost_usd_micros.max(other.cost_usd_micros), input_tokens: self.input_tokens.max(other.input_tokens),
                 output_tokens: self.output_tokens.max(other.output_tokens) }
    }
}

const TITLE_MAX: usize = 60;

/// A thread's title from its first message: one line, at most 60 characters, cut on a word.
pub fn title_from(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.is_empty() {
        return "New chat".into();
    }
    if flat.chars().count() <= TITLE_MAX {
        return flat;
    }
    let cut: String = flat.chars().take(TITLE_MAX).collect();
    let cut = match cut.rfind(' ') {
        Some(i) if i > TITLE_MAX / 2 => cut[..i].to_string(),
        _ => cut,
    };
    format!("{}…", cut.trim_end_matches([',', '.', ':', ';', ' ']))
}

const THREAD_COLS: &str = "id, agent_actor_id, COALESCE(title, 'New chat'), session_id, created_at, updated_at, cost_usd_micros, input_tokens, output_tokens,
    created_by, kind, task_ids_json, answered_at, dismissed_at, cli, session_cli,
    (SELECT count(*) FROM pending_actions p WHERE p.thread_id = chat_threads.id AND p.status = 'pending'),
    (SELECT lm.role || ':' || substr(lm.body_md, 1, 300) FROM chat_messages lm
       WHERE lm.thread_id = chat_threads.id AND lm.deleted_at IS NULL AND lm.role IN ('user', 'agent') AND trim(COALESCE(lm.body_md, '')) <> ''
       ORDER BY lm.rowid DESC LIMIT 1)";
/// How many columns `THREAD_COLS` has: a query's own columns come after them.
const THREAD_COL_COUNT: usize = 18;

fn thread_row(r: &rusqlite::Row) -> rusqlite::Result<ChatThread> {
    let task_ids: Vec<String> = serde_json::from_str(&r.get::<_, String>(11)?).unwrap_or_default();
    let (kind, answered_at, dismissed_at): (Option<String>, Option<i64>, Option<i64>) = (r.get(10)?, r.get(12)?, r.get(13)?);
    let last: Option<String> = r.get(17)?;
    let (last_role, last_text) = match last.as_deref().and_then(|l| l.split_once(':')) {
        Some((role, text)) => (Some(role.to_string()), Some(text.to_string())),
        None => (None, None),
    };
    Ok(ChatThread { id: r.get(0)?, agent_id: r.get(1)?, title: r.get(2)?, session_id: r.get(3)?, created_at: r.get(4)?, updated_at: r.get(5)?,
                    cost_usd_micros: r.get(6)?, input_tokens: r.get(7)?, output_tokens: r.get(8)?, created_by: r.get(9)?,
                    waiting: kind.is_some() && answered_at.is_none() && dismissed_at.is_none(), kind, task_ids, tasks: vec![], answered_at, dismissed_at,
                    cli: r.get(14)?, session_cli: r.get(15)?, pending_actions: r.get(16)?,
                    last_role, last_text })
}

/// The chats with calls of the Chief's that wait for your approval (GA-102), newest activity first: they wait for
/// you in the Inbox. The database picks them (GA-191).
pub fn chats_with_pending(db: &Db) -> Result<Vec<ChatThread>> {
    threads_where(db, "id IN (SELECT thread_id FROM pending_actions WHERE status = 'pending')", None)
}

/// The chats read with `thread_row` as Hersir shows them, with the identifiers of their cards (`with_tasks`). HT-18: a chat
/// carries no mark of a tool from outside Hersir any more: an answer does, while it runs (the app's `chat::mark_answer`). The
/// column `chat_threads.outside_tool` stays, unread (A8: no column is dropped).
fn as_shown(c: &rusqlite::Connection, threads: Vec<ChatThread>) -> Result<Vec<ChatThread>> {
    with_tasks(c, threads)
}

/// Fills in the identifiers of the cards Chief chats are about: one lookup for all the chats' cards (GA-191).
fn with_tasks(c: &rusqlite::Connection, mut threads: Vec<ChatThread>) -> Result<Vec<ChatThread>> {
    let ids: Vec<&String> = threads.iter().flat_map(|t| &t.task_ids).collect();
    let found = identifiers(c, &ids)?;
    for t in &mut threads {
        t.tasks = t.task_ids.iter().filter_map(|id| found.get(id).cloned()).collect();
    }
    Ok(threads)
}

/// HT-7: fills in the identifiers of the cards the items among `msgs` are about, with one lookup too.
fn with_item_tasks(c: &rusqlite::Connection, msgs: &mut [ChatMessage]) -> Result<()> {
    let found = {
        let ids: Vec<&String> = msgs.iter().filter_map(|m| m.item.as_ref()).flat_map(|i| &i.task_ids).collect();
        identifiers(c, &ids)?
    };
    for i in msgs.iter_mut().filter_map(|m| m.item.as_mut()) {
        i.tasks = i.task_ids.iter().filter_map(|id| found.get(id).cloned()).collect();
    }
    Ok(())
}

/// The identifiers of the cards `ids`, by id: one lookup for them all, none for no cards. A card that was deleted has none.
fn identifiers(c: &rusqlite::Connection, ids: &[&String]) -> Result<HashMap<String, String>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let mut st = c.prepare_cached("SELECT t.id, t.identifier FROM json_each(?1) j JOIN tasks t ON t.id = j.value AND t.deleted_at IS NULL")?;
    Ok(st.query_map([serde_json::to_string(ids)?], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)
}

pub fn create_thread(db: &Db, you: &str, agent_id: &str, first_text: &str) -> Result<String> {
    create_thread_on(db, you, agent_id, first_text, None)
}

/// A new chat of yours that runs on `cli`; None: on the Chief's. HT-6: the app makes none with this, as you write in one chat
/// (`main_thread`); tests and examples do.
pub fn create_thread_on(db: &Db, you: &str, agent_id: &str, first_text: &str, cli: Option<&str>) -> Result<String> {
    let title = title_from(first_text);
    let cli = chat_cli(db, cli)?;
    db.write(Some(you), |w| insert_thread(w, you, agent_id, &title, cli.as_deref()))
}

/// A new chat of yours with the Chief `agent_id`, titled `title`, inside a write. Returns its id.
fn insert_thread(w: &Writer, you: &str, agent_id: &str, title: &str, cli: Option<&str>) -> Result<String> {
    let c = w.conn();
    let now = ids::now_ms();
    let id = ids::new_id();
    c.execute(
        "INSERT INTO chat_threads(id, created_at, updated_at, created_by, updated_by, org_id, agent_actor_id, title, cli) VALUES (?1, ?2, ?2, ?3, ?3, ?4, ?5, ?6, ?7)",
        rusqlite::params![id, now, you, util::org_id(c)?, agent_id, title, cli],
    )?;
    w.insert("chat_threads", &id, serde_json::json!({"agent": agent_id, "title": title, "cli": cli}))?;
    Ok(id)
}

/// HT-6: the title of a main chat that had to be made (`main_thread`); a chat you had already keeps its own.
pub const WITH_THE_CHIEF: &str = "Chat with the Chief";

/// HT-6: the setting that holds the id of the one chat you write in (`main_thread`), so it stays that chat after a restart.
pub const MAIN_CHAT: &str = "main_chat";

/// HT-6: the one chat you write in: the one kept for it before (`MAIN_CHAT`). The first time, and when that one was deleted
/// since, it is the chat you wrote in last (`last_written_thread`), else, in the same write, a new chat of yours with the Chief
/// `agent_id`, titled `WITH_THE_CHIEF`. Every other chat is an earlier chat, there to read. Returns its id and whether it is
/// new.
pub fn main_thread(db: &Db, you: &str, agent_id: &str) -> Result<(String, bool)> {
    // Every message you send asks for it: once it is kept, that only reads.
    if let Some(id) = db.read(kept_main_thread)? {
        return Ok((id, false));
    }
    db.write(Some(you), |w| {
        let (id, is_new) = match main_thread_in(w.conn())? {
            Some(id) => (id, false),
            None => (insert_thread(w, you, agent_id, WITH_THE_CHIEF, None)?, true),
        };
        crate::settings::set_in(w, MAIN_CHAT, &id)?;
        Ok((id, is_new))
    })
}

/// HT-6: the id of the chat `main_thread` gives, without keeping or making one. None: you wrote in no chat yet, so
/// `main_thread` would make it.
pub fn main_thread_id(db: &Db) -> Result<Option<String>> {
    db.read(main_thread_in)
}

/// `main_thread_id` on a connection that is open already.
pub(crate) fn main_thread_in(c: &rusqlite::Connection) -> Result<Option<String>> {
    match kept_main_thread(c)? {
        Some(id) => Ok(Some(id)),
        None => last_written_thread(c),
    }
}

/// The chat `MAIN_CHAT` names, when it exists.
fn kept_main_thread(c: &rusqlite::Connection) -> Result<Option<String>> {
    if_there(c, crate::settings::get_in(c, MAIN_CHAT)?)
}

/// The chat of yours you wrote in last: the one with your newest message, sent or waiting in its queue. Not a chat the Chief
/// started, and a message Claude Desktop sent isn't one you wrote. None: you wrote in none. HT-4: a chat of the Chief in a
/// terminal, which Hersir had until then, has none of your messages (nobody could send there), so it is never this one.
fn last_written_thread(c: &rusqlite::Connection) -> Result<Option<String>> {
    Ok(c.query_row(
        "SELECT t.id FROM chat_threads t
           JOIN (SELECT thread_id, created_at, meta_json FROM chat_messages WHERE role = 'user' AND deleted_at IS NULL
                 UNION ALL
                 SELECT thread_id, created_at, meta_json FROM chat_queue) m ON m.thread_id = t.id
          WHERE t.deleted_at IS NULL AND t.kind IS NULL AND t.coordinator_of IS NULL
            AND json_extract(m.meta_json, '$.from') IS NOT ?1
          ORDER BY m.created_at DESC, t.rowid DESC LIMIT 1",
        [CLAUDE_DESKTOP], |r| r.get(0)).optional()?)
}

/// `id`, when it is a chat that isn't deleted.
fn if_there(c: &rusqlite::Connection, id: Option<String>) -> Result<Option<String>> {
    let Some(id) = id else { return Ok(None) };
    match get_thread_in(c, &id) {
        Ok(()) => Ok(Some(id)),
        Err(Error::NotFound(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

/// HT-4: the settings the Chief in a terminal kept (GA-407, GA-408, GA-431), which Hersir no longer has: the chat of its
/// default session, the chats of its named sessions, and its CLI sessions that used a tool from outside Hersir.
pub const TERMINAL_SETTINGS: [&str; 3] = ["chief_terminal_chat", "chief_terminal_chats", "chief_terminal_marks"];

/// Set once `delete_terminal_settings` ran on this database: when, and how many settings it deleted.
pub const TERMINAL_SETTINGS_DELETED: &str = "terminal_chief_deleted";

/// HT-4, once per database: the settings of the Chief in a terminal (`TERMINAL_SETTINGS`) go. Its chats stay, as earlier
/// chats to read, with their titles ("Chief in the terminal", "Chief in the terminal · DSO") and messages. A snapshot from
/// before brings the settings back without the mark, so they go at the start after the restore. Returns how many it deleted.
pub fn delete_terminal_settings(db: &Db) -> Result<usize> {
    if crate::settings::get::<Value>(db, TERMINAL_SETTINGS_DELETED)?.is_some() {
        return Ok(0);
    }
    db.write(None, |w| {
        let mut deleted = 0;
        for key in TERMINAL_SETTINGS {
            deleted += w.conn().execute("DELETE FROM settings WHERE key=?1", [key])?;
        }
        crate::settings::set_in(w, TERMINAL_SETTINGS_DELETED, &serde_json::json!({"at": ids::now_ms(), "deleted": deleted}))?;
        Ok(deleted)
    })
}

/// GA-351: who a message of yours came from, in its meta (`from`), when it came from Claude Desktop's ask_chief: saved as
/// yours, but the Chief's answer to it has Claude Desktop's limits, and a path in it isn't one you named.
pub const CLAUDE_DESKTOP: &str = "claude-desktop";

/// GA-351: the meta of a message from Claude Desktop (`CLAUDE_DESKTOP`), sent or queued: `{"from": "claude-desktop"}`.
pub fn desktop_meta() -> Value {
    serde_json::json!({"from": CLAUDE_DESKTOP})
}

/// GA-351: whether a message's meta (`ChatMessage::meta`, `QueuedMessage::meta`) says it came from Claude Desktop.
pub fn from_desktop(meta: Option<&Value>) -> bool {
    meta.and_then(|m| m.get("from")).and_then(Value::as_str) == Some(CLAUDE_DESKTOP)
}

/// HT-177: the device of your account a message of yours was written on, when it wasn't this computer: another computer or
/// the phone, as the host's `dispatch` knows its caller (its id, and its name as Hersir Cloud lists it, like "linux pc").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct SentFrom {
    pub id: String,
    pub name: String,
}

/// HT-177: the key of a message's meta that names the device it was written on (`SentFrom`), sent or queued.
pub const DEVICE: &str = "device";

/// HT-177: `meta` with the device the message was written on (`from`), `{"device": {"id", "name"}}`; a message written on
/// this computer (None) keeps its meta as it is. The name is trimmed and at most 255 characters; an empty one is the id's.
pub fn with_device(meta: Option<Value>, from: Option<&SentFrom>) -> Option<Value> {
    let Some(from) = from.filter(|f| !f.id.trim().is_empty()) else { return meta };
    let name: String = from.name.trim().chars().take(255).collect();
    let name = if name.is_empty() { from.id.trim().to_string() } else { name };
    let mut o = meta.and_then(|m| m.as_object().cloned()).unwrap_or_default();
    o.insert(DEVICE.into(), serde_json::json!({ "id": from.id.trim().to_ascii_lowercase(), "name": name }));
    Some(Value::Object(o))
}

/// HT-177: the device a message's meta says it was written on; None: this computer (the host).
pub fn sent_from(meta: Option<&Value>) -> Option<SentFrom> {
    serde_json::from_value(meta?.get(DEVICE)?.clone()).ok()
}

impl ChatMessage {
    /// GA-351: a message of yours that came from Claude Desktop (`from_desktop`), not one you typed in Hersir.
    pub fn from_desktop(&self) -> bool {
        self.role == "user" && from_desktop(self.meta.as_ref())
    }
}

/// GA-342: the newest message in the chat from you, the Chief or Hersir (a tool call isn't one): its id, None without one.
/// Claude Desktop's chief_reply waits for it to change.
pub fn newest_said(db: &Db, thread_id: &str) -> Result<Option<String>> {
    db.read(|c| Ok(c.query_row("SELECT id FROM chat_messages WHERE thread_id=?1 AND deleted_at IS NULL AND role IN ('user', 'agent', 'system')
                                ORDER BY rowid DESC LIMIT 1", [thread_id], |r| r.get(0)).optional()?))
}

/// HT-8: the last `limit` messages in the chat from you, the Chief and Hersir (as `newest_said`: no tool call), in the order they
/// were written, each as `messages` gives it; with `after` (a message's id, a tool call's too) only those written after it. An
/// `after` that isn't a message of the chat is refused. Claude Desktop's chief_reply and its view of the chat ask for them every
/// few seconds while the Chief works: the main chat goes on for months, so they don't read the whole of it.
pub fn last_said(db: &Db, thread_id: &str, after: Option<&str>, limit: usize) -> Result<Vec<ChatMessage>> {
    db.read(|c| {
        let from: i64 = match after {
            Some(id) => c.query_row("SELECT rowid FROM chat_messages WHERE id=?1 AND thread_id=?2 AND deleted_at IS NULL", [id, thread_id], |r| r.get(0))
                .optional()?.ok_or_else(|| Error::NotFound(format!("message {id}")))?,
            None => 0,
        };
        let mut st = c.prepare(&format!("{MSG_SELECT} WHERE m.thread_id=?1 AND m.deleted_at IS NULL AND m.role IN ('user', 'agent', 'system')
                                           AND m.rowid > ?2 ORDER BY m.rowid DESC LIMIT ?3"))?;
        let mut msgs = st.query_map(rusqlite::params![thread_id, from, limit as i64], msg_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        msgs.reverse();
        with_files(c, &mut msgs)?;
        with_item_tasks(c, &mut msgs)?;
        Ok(msgs)
    })
}

/// A chat's own pick of coding CLI, checked: it is in Settings and can run the Chief's chat. None or empty: none.
fn chat_cli(db: &Db, cli: Option<&str>) -> Result<Option<String>> {
    let Some(id) = cli.map(str::trim).filter(|c| !c.is_empty()) else { return Ok(None) };
    let c = crate::clis::get(db, id)?;
    if let Some(p) = crate::clis::chat_problem(&c) {
        return Err(Error::Invalid(format!("{} can't run the chat: {p}", c.name)));
    }
    Ok(Some(c.id))
}

/// Runs on under the text box: the chat's next answers run on `cli`; None: on the Chief's Runs on again.
pub fn set_cli(db: &Db, you: &str, thread_id: &str, cli: Option<&str>) -> Result<ChatThread> {
    let cli = chat_cli(db, cli)?;
    db.write(Some(you), |w| {
        let n = w.conn().execute("UPDATE chat_threads SET cli=?2 WHERE id=?1 AND deleted_at IS NULL", rusqlite::params![thread_id, cli])?;
        if n == 0 {
            return Err(Error::NotFound(format!("chat {thread_id}")));
        }
        w.update("chat_threads", thread_id, serde_json::json!({"cli": cli}))
    })?;
    get_thread(db, thread_id)
}

/// The coding CLI a chat's next answer runs on: its own pick, else the Chief's Runs on (`lead_adapter`), also when
/// its pick has been removed from Settings.
pub fn runs_on(db: &Db, thread: &ChatThread, lead_adapter: Option<&str>) -> Result<crate::clis::Cli> {
    if let Some(c) = thread.cli.as_deref().and_then(|id| crate::clis::get(db, id).ok()) {
        return Ok(c);
    }
    crate::clis::get(db, lead_adapter.unwrap_or_default())
}

/// Newest activity first.
pub fn list_threads(db: &Db) -> Result<Vec<ChatThread>> {
    threads(db, None)
}

/// The `limit` chats with the newest activity, newest first.
pub fn recent_threads(db: &Db, limit: usize) -> Result<Vec<ChatThread>> {
    threads(db, Some(limit))
}

/// HT-44: a Coordinator's own thread is never among them (`coordinator::thread`).
fn threads(db: &Db, limit: Option<usize>) -> Result<Vec<ChatThread>> {
    threads_where(db, "coordinator_of IS NULL", limit)
}

/// The chats for which `filter` (SQL on `chat_threads`) holds, newest activity first, at most `limit`.
fn threads_where(db: &Db, filter: &str, limit: Option<usize>) -> Result<Vec<ChatThread>> {
    // SQLite reads a negative LIMIT as no limit.
    let limit = limit.map_or(-1, |n| i64::try_from(n).unwrap_or(i64::MAX));
    db.read(|c| {
        let mut st = c.prepare(&format!(
            "SELECT {THREAD_COLS} FROM chat_threads WHERE deleted_at IS NULL AND ({filter}) ORDER BY updated_at DESC, rowid DESC LIMIT ?1"))?;
        as_shown(c, st.query_map([limit], thread_row)?.collect::<rusqlite::Result<Vec<_>>>()?)
    })
}

/// A chat the search of Earlier chats finds, with the newest of its messages (yours or the Chief's) whose text matches. No
/// message: only its title matches, or there was nothing to search for.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadHit {
    pub thread: ChatThread,
    pub message: Option<ChatMessage>,
}

/// `text` anywhere, for `LIKE … ESCAPE '\'`: its `%` and `_` match themselves.
fn like_pattern(text: &str) -> String {
    let mut p = String::from("%");
    for ch in text.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            p.push('\\');
        }
        p.push(ch);
    }
    p.push('%');
    p
}

/// Earlier chats (#/chats): the chats whose title, or the text of one of your messages or the Chief's, holds `query` (case
/// ignored for A to Z), newest activity first, each once. Tool calls, Gizai's notes and deleted chats and messages are
/// left out. An empty query lists every chat.
pub fn search_threads(db: &Db, query: &str) -> Result<Vec<ThreadHit>> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(list_threads(db)?.into_iter().map(|thread| ThreadHit { thread, message: None }).collect());
    }
    let pattern = like_pattern(query);
    db.read(|c| {
        // One pass over the messages: per chat, the newest one that matches.
        let mut st = c.prepare(&format!(
            "SELECT {THREAD_COLS}, hit.message_rowid FROM chat_threads
             LEFT JOIN (SELECT thread_id, MAX(rowid) AS message_rowid FROM chat_messages
                        WHERE deleted_at IS NULL AND role IN ('user', 'agent') AND body_md LIKE ?1 ESCAPE '\\' GROUP BY thread_id) hit
               ON hit.thread_id = chat_threads.id
             WHERE chat_threads.deleted_at IS NULL AND chat_threads.coordinator_of IS NULL
               AND (COALESCE(title, 'New chat') LIKE ?1 ESCAPE '\\' OR hit.message_rowid IS NOT NULL)
             ORDER BY chat_threads.updated_at DESC, chat_threads.rowid DESC"))?;
        let found = st.query_map([&pattern], |r| Ok((thread_row(r)?, r.get::<_, Option<i64>>(THREAD_COL_COUNT)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let (threads, rowids): (Vec<_>, Vec<_>) = found.into_iter().unzip();
        let mut msg = c.prepare(&format!("{MSG_SELECT} WHERE m.rowid=?1"))?;
        as_shown(c, threads)?.into_iter().zip(rowids).map(|(thread, rowid)| -> Result<ThreadHit> {
            let mut message = rowid.map(|r| msg.query_row([r], msg_row)).transpose()?;
            with_item_tasks(c, message.as_mut_slice())?;
            Ok(ThreadHit { thread, message })
        }).collect()
    })
}

pub fn get_thread(db: &Db, id: &str) -> Result<ChatThread> {
    db.read(|c| {
        let t = c.query_row(&format!("SELECT {THREAD_COLS} FROM chat_threads WHERE id=?1 AND deleted_at IS NULL"), [id], thread_row)
            .optional()?.ok_or_else(|| Error::NotFound(format!("chat {id}")))?;
        Ok(as_shown(c, vec![t])?.remove(0))
    })
}

/// The chats the Chief started that still wait for you, newest activity first. The database picks them (GA-191), as
/// `thread_row` tells `waiting`. HT-7: Hersir makes no such chats any more (`add_item`), and those from before that still wait
/// become items when it starts (`lead_chats_to_items`).
pub fn waiting_lead_chats(db: &Db) -> Result<Vec<ChatThread>> {
    threads_where(db, "kind IS NOT NULL AND answered_at IS NULL AND dismissed_at IS NULL", None)
}

pub const LEAD_KINDS: [&str; 2] = ["question", "approval"];

/// The Chief asks you something in a chat of its own, as it did before HT-7: `body_md` is its first message, saved as the
/// agent's. One waiting Chief chat per card: when one of `task_ids` already has one, the message goes there instead (it
/// moves to the top again, and its cards are joined). Returns the chat's id and whether it was a new chat. The app makes none
/// with this any more, as what the Chief asks lands in the main chat (`add_item`); tests and examples do.
pub fn start_lead_chat(db: &Db, agent_id: &str, title: &str, kind: &str, task_ids: &[String], body_md: &str, run_id: Option<&str>)
    -> Result<(String, bool)> {
    if !LEAD_KINDS.contains(&kind) {
        return Err(Error::Invalid(format!("a chat the Chief starts is a question or an approval, not {kind}")));
    }
    if body_md.trim().is_empty() {
        return Err(Error::Invalid("write the first message (body_md)".into()));
    }
    let title = title_from(title);
    let existing = waiting_lead_chats(db)?.into_iter().find(|t| t.agent_id == agent_id && t.task_ids.iter().any(|id| task_ids.contains(id)));
    let (id, new) = match existing {
        Some(t) => {
            let mut ids = t.task_ids.clone();
            ids.extend(task_ids.iter().filter(|id| !t.task_ids.contains(id)).cloned());
            db.write(Some(agent_id), |w| {
                w.conn().execute("UPDATE chat_threads SET task_ids_json=?2 WHERE id=?1", rusqlite::params![t.id, serde_json::to_string(&ids)?])?;
                Ok(())
            })?;
            (t.id, false)
        }
        None => {
            let id = db.write(Some(agent_id), |w| {
                let c = w.conn();
                let now = ids::now_ms();
                let id = ids::new_id();
                c.execute(
                    "INSERT INTO chat_threads(id, created_at, updated_at, created_by, updated_by, org_id, agent_actor_id, title, kind, task_ids_json)
                     VALUES (?1, ?2, ?2, ?3, ?3, ?4, ?3, ?5, ?6, ?7)",
                    rusqlite::params![id, now, agent_id, util::org_id(c)?, title, kind, serde_json::to_string(task_ids)?],
                )?;
                w.insert("chat_threads", &id, serde_json::json!({"agent": agent_id, "title": title, "kind": kind, "tasks": task_ids}))?;
                Ok(id)
            })?;
            (id, true)
        }
    };
    add_message(db, NewMessage { thread_id: id.clone(), role: "agent".into(), author_id: Some(agent_id.to_string()), body_md: Some(body_md.trim().to_string()),
                                 run_id: run_id.map(str::to_string), ..Default::default() })?;
    Ok((id, new))
}

/// You dismissed a Chief chat: it stays, no longer waiting.
pub fn dismiss(db: &Db, you: &str, thread_id: &str) -> Result<()> {
    db.write(Some(you), |w| {
        let n = w.conn().execute("UPDATE chat_threads SET dismissed_at=COALESCE(dismissed_at, ?2) WHERE id=?1 AND deleted_at IS NULL",
                                 rusqlite::params![thread_id, ids::now_ms()])?;
        if n == 0 {
            return Err(Error::NotFound(format!("chat {thread_id}")));
        }
        w.update("chat_threads", thread_id, serde_json::json!({"dismissed": true}))
    })
}

// ---- what the Chief asks you in the main chat (HT-7) ----

/// HT-7: the most ready answers an item has, and the longest one (characters): a few words on a button.
pub const ANSWERS_MAX: usize = 3;
pub const ANSWER_MAX: usize = 80;
/// Chief questions: the most questions one ask holds, and the longest question, line under an answer and preview (characters).
pub const QUESTIONS_MAX: usize = 4;
pub const QUESTION_MAX: usize = 200;
pub const DESCRIPTION_MAX: usize = 160;
pub const PREVIEW_MAX: usize = 2_000;

/// HT-7: what the Chief asks you (its ask_you tool), for `add_item`.
#[derive(Debug, Clone, Default)]
pub struct NewItem {
    pub title: String,
    /// question | approval (`LEAD_KINDS`)
    pub kind: String,
    /// The cards it is about (ids).
    pub task_ids: Vec<String>,
    /// What it found, what it recommends and what it needs from you.
    pub body_md: String,
    /// Up to `ANSWERS_MAX` ready answers.
    pub answers: Vec<String>,
    /// The run that asks: a board check's, or an answer's in the chat.
    pub run_id: Option<String>,
    /// HT-81: which of `answers` the one who asks recommends, 1 for the first; None for none.
    pub recommended: Option<i64>,
    /// Chief questions: its questions, in the place of `answers` and `recommended` (empty: a plain ask).
    pub questions: Vec<Question>,
}

/// HT-7: an item that landed in the main chat (`add_item`).
#[derive(Debug, Clone)]
pub struct AddedItem {
    pub item: ChatItem,
    /// The items that waited for the same cards, whose place it took: they no longer wait.
    pub replaced: Vec<ChatItem>,
}

/// HT-7: an item's ready answers as they are kept: each on one line and trimmed, so what its button says is what it sends, and
/// each once. More than `ANSWERS_MAX`, or one longer than `ANSWER_MAX` characters, is refused; an empty one is left out.
fn ready_answers(answers: &[String]) -> Result<Vec<String>> {
    let mut out: Vec<String> = vec![];
    for a in answers {
        let a = a.split_whitespace().collect::<Vec<_>>().join(" ");
        if a.chars().count() > ANSWER_MAX {
            return Err(Error::Invalid(format!("a ready answer is at most {ANSWER_MAX} characters, and this one isn't: {}", shorten(&a, 40))));
        }
        if !a.is_empty() && !out.contains(&a) {
            out.push(a);
        }
    }
    if out.len() > ANSWERS_MAX {
        return Err(Error::Invalid(format!("give at most {ANSWERS_MAX} ready answers, not {}", out.len())));
    }
    Ok(out)
}

/// HT-81: which of the ready answers kept (`kept`, as `ready_answers` gives them from `given`) the one who asks recommends:
/// `recommended` counts in `given`, 1 for the first, and names that answer where it is kept. A number that names none of them
/// (0, past the last, an empty one, or with no ready answers at all) is refused with why. None: no recommendation.
fn recommended_of(given: &[String], kept: &[String], recommended: Option<i64>) -> Result<Option<i64>> {
    let Some(n) = recommended else { return Ok(None) };
    if kept.is_empty() {
        return Err(Error::Invalid(format!("recommended is {n}, but there are no ready answers to recommend: give them (answers), or leave \
                                           recommended out. Nothing was asked.")));
    }
    let named = usize::try_from(n).ok().filter(|i| *i >= 1).and_then(|i| given.get(i - 1))
        .map(|a| a.split_whitespace().collect::<Vec<_>>().join(" ")).and_then(|a| kept.iter().position(|k| *k == a));
    match named {
        Some(i) => Ok(Some(i as i64 + 1)),
        None => Err(Error::Invalid(format!("recommended is {n}, but that names none of the {} ready answers: give 1 for the first, up to {}, \
                                            or leave it out. Nothing was asked.", kept.len(), kept.len()))),
    }
}

/// Chief questions: an ask's questions as they are kept (`add_item`). Each one's words, and its answers' labels and lines, on
/// one line and trimmed; each label once, at most `ANSWERS_MAX` (`ready_answers`); previews trimmed; `recommended` as
/// `recommended_of` names it. With two questions or more each needs its words and two or three answers; several picks need two
/// answers or more. What doesn't fit is refused with why.
fn ready_questions(given: &[Question]) -> Result<Vec<Question>> {
    let refuse = |why: String| Err(Error::Invalid(format!("{why}. Nothing was asked.")));
    if given.len() > QUESTIONS_MAX {
        return refuse(format!("ask at most {QUESTIONS_MAX} questions at once, not {}", given.len()));
    }
    let several = given.len() > 1;
    let one_line = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = vec![];
    for (i, q) in given.iter().enumerate() {
        let which = if several { format!("question {}", i + 1) } else { "the question".into() };
        let question = one_line(&q.question);
        if question.chars().count() > QUESTION_MAX {
            return refuse(format!("{which} is at most {QUESTION_MAX} characters, and this one isn't: {}", shorten(&question, 40)));
        }
        if several && question.is_empty() {
            return refuse(format!("{which} needs its question (question)"));
        }
        let labels: Vec<String> = q.answers.iter().map(|a| a.label.clone()).collect();
        let kept = ready_answers(&labels)?;
        let mut answers = vec![];
        for label in &kept {
            let Some(a) = q.answers.iter().find(|a| one_line(&a.label) == *label) else { continue };
            let description = a.description.as_deref().map(one_line).filter(|d| !d.is_empty());
            if description.as_ref().is_some_and(|d| d.chars().count() > DESCRIPTION_MAX) {
                return refuse(format!("a description is at most {DESCRIPTION_MAX} characters, one line, and the one of {label} isn't"));
            }
            let preview = a.preview.as_deref().map(str::trim).filter(|p| !p.is_empty()).map(str::to_string);
            if preview.as_ref().is_some_and(|p| p.chars().count() > PREVIEW_MAX) {
                return refuse(format!("a preview is at most {PREVIEW_MAX} characters, and the one of {label} isn't"));
            }
            answers.push(Answer { label: label.clone(), description, preview });
        }
        if several && answers.len() < 2 {
            return refuse(format!("{which} needs two or three ready answers"));
        }
        if q.multiple && answers.len() < 2 {
            return refuse(format!("{which} takes several picks (multiple), so it needs at least two ready answers"));
        }
        let recommended = recommended_of(&labels, &kept, q.recommended)?;
        out.push(Question { question, answers, recommended, multiple: q.multiple });
    }
    Ok(out)
}

/// HT-7: the Chief asks you something in the main chat `thread_id` (`main_thread`): a message of its with what it asks (`Ask`),
/// which waits for you until you answer it (`answer_meta`) or dismiss it (`dismiss_item`). One item per card waits: an item
/// from an earlier run whose cards are all among the new one's gives its place to it, so asking again about a card doesn't
/// leave two questions about it (it stays in the chat to read); two that one run asks both wait. HT-18: it marks no chat, as a
/// chat carries no mark of a tool from outside Hersir any more (GA-319's mark went): the answer the Chief asks from does.
pub fn add_item(db: &Db, agent_id: &str, thread_id: &str, new: &NewItem) -> Result<AddedItem> {
    if !LEAD_KINDS.contains(&new.kind.as_str()) {
        return Err(Error::Invalid(format!("what you ask the user is a question or an approval, not {}", new.kind)));
    }
    if new.body_md.trim().is_empty() {
        return Err(Error::Invalid("write what you ask (body_md)".into()));
    }
    // Chief questions: with questions, its answers and recommended are the first one's, so an older Hersir shows them
    let (questions, answers, recommended) = if new.questions.is_empty() {
        let answers = ready_answers(&new.answers)?;
        let recommended = recommended_of(&new.answers, &answers, new.recommended)?;
        (vec![], answers, recommended)
    } else {
        if !new.answers.is_empty() || new.recommended.is_some() {
            return Err(Error::Invalid("give questions, or answers and recommended: not both. Nothing was asked.".into()));
        }
        let questions = ready_questions(&new.questions)?;
        let first = &questions[0];
        let (answers, recommended) = (first.answers.iter().map(|a| a.label.clone()).collect(), first.recommended);
        (questions, answers, recommended)
    };
    db.write(Some(agent_id), |w| {
        let earlier = items_in(w.conn(), &format!("m.thread_id = ?1 AND m.author_actor_id = ?2 AND {ITEM_WAITS}"), &[&thread_id, &agent_id])?;
        let id = insert_item(w, agent_id, thread_id, &NewItem { recommended, questions: questions.clone(), ..new.clone() }, &answers, None)?;
        let mut replaced = vec![];
        for m in earlier.into_iter().filter(|m| gives_place(m, new)) {
            w.conn().execute("UPDATE chat_messages SET dismissed_at=?2 WHERE id=?1", rusqlite::params![m.id, ids::now_ms()])?;
            w.update("chat_messages", &m.id, serde_json::json!({"replacedBy": id}))?;
            replaced.extend(get_message(w.conn(), &m.id)?.as_item());
        }
        Ok(AddedItem { item: get_item(w.conn(), &id)?, replaced })
    })
}

/// Whether the waiting item `m` gives its place to `new` (`add_item`): it is about cards, all of them among `new`'s, and
/// another run asked it. HT-81: so one about no card never gives its place, and one about no card takes no other's.
fn gives_place(m: &ChatMessage, new: &NewItem) -> bool {
    let cards = m.item.as_ref().map(|i| i.task_ids.as_slice()).unwrap_or_default();
    !cards.is_empty() && cards.iter().all(|id| new.task_ids.contains(id)) && (new.run_id.is_none() || m.run_id != new.run_id)
}

/// Puts an item in a chat as the Chief's message, inside a write; `answers` as `ready_answers` gives them. `from`: the chat it
/// was asked in before HT-7 and when (`lead_chats_to_items`). HT-81: `new.recommended` (checked already, `recommended_of`)
/// goes in the message's meta beside its title, and so do its questions (`ready_questions`), when it has them. Returns the
/// message's id.
fn insert_item(w: &Writer, agent_id: &str, thread_id: &str, new: &NewItem, answers: &[String], from: Option<(&str, i64)>) -> Result<String> {
    let mut meta = serde_json::json!({"title": title_from(&new.title)});
    if let Some((chat, _)) = from {
        meta["chat"] = chat.into();
    }
    if let Some(n) = new.recommended {
        meta[RECOMMENDED] = n.into();
    }
    if !new.questions.is_empty() {
        meta[QUESTIONS] = serde_json::to_value(&new.questions)?;
    }
    let id = insert_message(w, &NewMessage { thread_id: thread_id.into(), role: "agent".into(), author_id: Some(agent_id.into()),
                                             body_md: Some(new.body_md.trim().into()), run_id: new.run_id.clone(), meta: Some(meta), ..Default::default() })?;
    w.conn().execute("UPDATE chat_messages SET kind=?2, task_ids_json=?3, answers_json=?4, created_at=COALESCE(?5, created_at) WHERE id=?1",
                     rusqlite::params![id, new.kind, serde_json::to_string(&new.task_ids)?, serde_json::to_string(answers)?, from.map(|(_, at)| at)])?;
    w.update("chat_messages", &id, serde_json::json!({"kind": new.kind, "tasks": new.task_ids}))?;
    Ok(id)
}

/// HT-81: the keys in an item's meta (beside `title`) for the ready answer recommended (1 for the first) and, once the one who
/// asked closed it (`close_item`), `{"by": "<its actor id>", "name": "<its name then>", "reason": "…"}`.
const RECOMMENDED: &str = "recommended";
const CLOSED: &str = "closed";
/// Chief questions: the key in an item's meta for its questions, when it has more than plain answers.
const QUESTIONS: &str = "questions";

/// HT-7: a message that is an item and waits for you, as SQL on `chat_messages m`: the words of 0028's index, so SQLite uses it.
const ITEM_WAITS: &str = "m.kind IS NOT NULL AND m.answered_at IS NULL AND m.dismissed_at IS NULL AND m.deleted_at IS NULL";

/// The items for which `filter` (SQL on `chat_messages m`) holds, newest first, with the identifiers of their cards.
fn items_in(c: &rusqlite::Connection, filter: &str, params: &[&dyn rusqlite::ToSql]) -> Result<Vec<ChatMessage>> {
    let mut st = c.prepare_cached(&format!("{MSG_SELECT} WHERE {filter} ORDER BY m.created_at DESC, m.rowid DESC"))?;
    let mut msgs = st.query_map(params, msg_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
    with_item_tasks(c, &mut msgs)?;
    Ok(msgs)
}

/// HT-7: what the Chief asked you that still waits for you, the newest first.
pub fn waiting_items(db: &Db) -> Result<Vec<ChatItem>> {
    // HT-44: not what a Coordinator asked in its own thread (`write::ask_you`)
    let filter = format!("{ITEM_WAITS} AND EXISTS (SELECT 1 FROM chat_threads t WHERE t.id = m.thread_id AND t.deleted_at IS NULL AND t.coordinator_of IS NULL)");
    Ok(db.read(|c| items_in(c, &filter, &[]))?.iter().filter_map(ChatMessage::as_item).collect())
}

/// HT-81: what `asker` asked you that still waits for you, in any chat (a Coordinator's in its own thread, the Chief's in the
/// main chat), the newest first: read_waiting lists them with their ids, so it can close one (`close_item`).
pub fn waiting_items_of(db: &Db, asker: &str) -> Result<Vec<ChatItem>> {
    let filter = format!("{ITEM_WAITS} AND m.author_actor_id = ?1 AND EXISTS (SELECT 1 FROM chat_threads t WHERE t.id = m.thread_id AND t.deleted_at IS NULL)");
    Ok(db.read(|c| items_in(c, &filter, &[&asker]))?.iter().filter_map(ChatMessage::as_item).collect())
}

/// HT-45: what the projects' Coordinators asked you in their own threads that still waits for you, the newest first. The main
/// chat's Waiting for you lists them too, and an answer there goes to the Coordinator's thread; `waiting_items` leaves them out.
pub fn coordinator_items(db: &Db) -> Result<Vec<ChatItem>> {
    let filter = format!("{ITEM_WAITS} AND EXISTS (SELECT 1 FROM chat_threads t WHERE t.id = m.thread_id AND t.deleted_at IS NULL AND t.coordinator_of IS NOT NULL)");
    Ok(db.read(|c| items_in(c, &filter, &[]))?.iter().filter_map(ChatMessage::as_item).collect())
}

/// HT-7: one item, waiting or not, by its message's id. A message that asks nothing isn't one.
pub fn item(db: &Db, id: &str) -> Result<ChatItem> {
    db.read(|c| get_item(c, id))
}

fn get_item(c: &rusqlite::Connection, id: &str) -> Result<ChatItem> {
    c.query_row("SELECT 1 FROM chat_messages WHERE id=?1 AND kind IS NOT NULL AND deleted_at IS NULL", [id], |_| Ok(())).optional()?
        .ok_or_else(|| Error::NotFound(format!("item {id}")))?;
    let mut item = get_message(c, id)?.as_item().ok_or_else(|| Error::NotFound(format!("item {id}")))?;
    if item.ask.answered_at.is_some() {
        item.answer = answer_of(c, &item.thread_id, id)?;
    }
    Ok(item)
}

/// HT-81: the first line of your message that answered the item `id` (`answer_meta`), sent or still in the queue of its chat
/// `thread_id` (an answer goes where it was asked, `mark_answered`; HT-45: also one to a Coordinator's from the main chat), at
/// most `ANSWER_MAX` characters (cut with "…"); the first such message when there are more. None when none is there.
fn answer_of(c: &rusqlite::Connection, thread_id: &str, id: &str) -> Result<Option<String>> {
    let body: Option<Option<String>> = c.query_row(
        "SELECT body_md FROM (
           SELECT body_md, created_at, 0 AS queued, rowid AS n FROM chat_messages
             WHERE thread_id = ?1 AND role = 'user' AND deleted_at IS NULL AND json_extract(meta_json, '$.answers') = ?2
           UNION ALL
           SELECT body_md, created_at, 1, rowid FROM chat_queue WHERE thread_id = ?1 AND json_extract(meta_json, '$.answers') = ?2)
         ORDER BY created_at, queued, n LIMIT 1", [thread_id, id], |r| r.get(0)).optional()?;
    Ok(body.map(|b| first_line(b.as_deref().unwrap_or_default(), ANSWER_MAX)))
}

/// HT-81: the first line of `text` with words in it, trimmed, at most `max` characters: a line of `max` characters stays
/// whole, a longer one is cut to `max` and ends in "…".
fn first_line(text: &str, max: usize) -> String {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
    if line.chars().count() <= max { line.to_string() } else { shorten_keep_lines(line, max) }
}

/// HT-81: why `close_item` refuses: the ask is another's.
pub fn not_yours(asker: &str) -> String {
    format!("That ask is {asker}'s: only the one who asked closes it. Nothing changed.")
}

/// HT-81: the one who asked (`asker`, the agent's actor id) closes its ask `id` that still waits for you and no longer matters,
/// with why (`reason`, one short sentence): it no longer waits (`dismissed_at`), and the chat shows it closed with the reason
/// (`Ask::closed`, kept in the message's meta beside its title). Another's ask, or one that no longer waits (answered,
/// dismissed, closed, or a newer one took its place), is refused with why, and nothing changes.
pub fn close_item(db: &Db, asker: &str, id: &str, reason: &str) -> Result<ChatItem> {
    let reason = reason.split_whitespace().collect::<Vec<_>>().join(" ");
    if reason.is_empty() {
        return Err(Error::Invalid("say why it no longer matters (reason), in one short sentence for the user. Nothing changed.".into()));
    }
    db.write(Some(asker), |w| {
        let c = w.conn();
        let item = get_item(c, id).map_err(|e| match e {
            Error::NotFound(_) => Error::Invalid(format!("There is no ask {id}: give its id as ask_you returned it (item.id) or read_waiting \
                                                          lists it. Nothing changed.")),
            other => other,
        })?;
        let (author, name): (Option<String>, Option<String>) = c.query_row(
            "SELECT m.author_actor_id, a.name FROM chat_messages m LEFT JOIN actors a ON a.id = m.author_actor_id WHERE m.id = ?1",
            [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        if author.as_deref() != Some(asker) {
            return Err(Error::Invalid(not_yours(name.as_deref().unwrap_or("someone else"))));
        }
        if !item.ask.waiting {
            let why = if item.ask.closed.is_some() { "you closed it already" }
                else if item.ask.answered_at.is_some() { "the user answered it" }
                else { "the user dismissed it, or a newer ask about its cards took its place" };
            return Err(Error::Invalid(format!("That ask no longer waits: {why}. Nothing changed.")));
        }
        let by: String = c.query_row("SELECT COALESCE(name, '') FROM actors WHERE id = ?1", [asker], |r| r.get(0)).optional()?.unwrap_or_default();
        let meta: Option<String> = c.query_row("SELECT meta_json FROM chat_messages WHERE id = ?1", [id], |r| r.get(0))?;
        let mut meta = meta.and_then(|m| serde_json::from_str::<Value>(&m).ok()).filter(Value::is_object).unwrap_or_else(|| serde_json::json!({}));
        meta[CLOSED] = serde_json::json!({"by": asker, "name": by, "reason": reason});
        c.execute("UPDATE chat_messages SET dismissed_at = ?2, meta_json = ?3 WHERE id = ?1", rusqlite::params![id, ids::now_ms(), meta.to_string()])?;
        w.update("chat_messages", id, serde_json::json!({"closed": true}))?;
        get_item(c, id)
    })
}

/// HT-7: you dismissed an item: it no longer waits for you, and stays in the chat to read. Once is enough: again changes
/// nothing.
pub fn dismiss_item(db: &Db, you: &str, id: &str) -> Result<ChatItem> {
    db.write(Some(you), |w| {
        let item = get_item(w.conn(), id)?;
        if item.ask.dismissed_at.is_some() {
            return Ok(item);
        }
        w.conn().execute("UPDATE chat_messages SET dismissed_at=?2 WHERE id=?1", rusqlite::params![id, ids::now_ms()])?;
        w.update("chat_messages", id, serde_json::json!({"dismissed": true}))?;
        get_item(w.conn(), id)
    })
}

/// HT-7: the meta of a message of yours that answers the item `item_id`, sent or queued: `{"answers": "<item_id>"}`.
pub fn answer_meta(item_id: &str) -> Value {
    serde_json::json!({"answers": item_id})
}

/// HT-7: the item a message's meta (`ChatMessage::meta`, `QueuedMessage::meta`) says it answers.
pub fn answers(meta: Option<&Value>) -> Option<&str> {
    meta?.get("answers")?.as_str()
}

/// HT-7: why a message can't answer an item that has its answer: a second click, or the answer came from another device.
pub const ANSWERED: &str = "You answered this already.";

/// HT-7: the item `id`, when a message in the chat `thread_id` can answer it: it was asked there and has no answer yet. One
/// you dismissed can still get one.
pub fn can_answer(db: &Db, thread_id: &str, id: &str) -> Result<ChatItem> {
    db.read(|c| answerable(c, thread_id, id))
}

fn answerable(c: &rusqlite::Connection, thread_id: &str, id: &str) -> Result<ChatItem> {
    let item = get_item(c, id).ok().filter(|i| i.thread_id == thread_id)
        .ok_or_else(|| Error::Invalid("What you answer isn't in this chat.".into()))?;
    if item.ask.answered_at.is_some() {
        return Err(Error::Invalid(ANSWERED.into()));
    }
    Ok(item)
}

/// HT-7: marks the item that a new message of yours in the chat answers, by its meta (`answers`), in the write that saves or
/// queues the message: it no longer waits. Fails, and with it that write, when it can't be answered there (`can_answer`).
fn mark_answered(w: &Writer, thread_id: &str, meta: Option<&Value>) -> Result<()> {
    let Some(id) = answers(meta) else { return Ok(()) };
    answerable(w.conn(), thread_id, id)?;
    w.conn().execute("UPDATE chat_messages SET answered_at=?2 WHERE id=?1", rusqlite::params![id, ids::now_ms()])?;
    w.update("chat_messages", id, serde_json::json!({"answered": true}))
}

/// HT-7, when Hersir starts: each chat the Chief started before it asked you in the main chat, and that still waits for you,
/// becomes one item there, with its title, kind and cards, the Chief's messages in it as its text, and when it last asked. The
/// main chat is the one `main_thread` gives; it keeps its place in the list, as nothing new was asked. The old chat no longer
/// waits and stays to read. HT-18: the main chat isn't marked when the old chat used a tool from outside Hersir, as a chat carries
/// no such mark any more. Returns how many there were; none the next time, as none waits any more.
pub fn lead_chats_to_items(db: &Db, you: &str) -> Result<usize> {
    // HT-94: `waiting_lead_chats` gives them newest first (updated_at DESC, rowid DESC). Its reverse is the oldest first and, for
    // chats last changed in the same millisecond, the order they were started in, so their items, read newest first
    // (created_at DESC, rowid DESC), keep that order too.
    let mut chats = waiting_lead_chats(db)?;
    chats.reverse();
    chats.sort_by_key(|t| t.updated_at);
    for t in &chats {
        let (main, _) = main_thread(db, you, &t.agent_id)?;
        let said: Vec<String> = messages(db, &t.id)?.into_iter().filter(|m| m.role == "agent").filter_map(|m| m.body_md)
            .map(|b| b.trim().to_string()).filter(|b| !b.is_empty()).collect();
        let new = NewItem { title: t.title.clone(), kind: t.kind.clone().unwrap_or_default(), task_ids: t.task_ids.clone(),
                            body_md: if said.is_empty() { t.title.clone() } else { said.join("\n\n") }, ..Default::default() };
        db.write(Some(&t.agent_id), |w| {
            let at: i64 = w.conn().query_row("SELECT updated_at FROM chat_threads WHERE id=?1", [&main], |r| r.get(0))?;
            insert_item(w, &t.agent_id, &main, &new, &[], Some((&t.id, t.updated_at)))?;
            w.conn().execute("UPDATE chat_threads SET updated_at=?2 WHERE id=?1", rusqlite::params![main, at])?;
            w.conn().execute("UPDATE chat_threads SET dismissed_at=?2 WHERE id=?1", rusqlite::params![t.id, ids::now_ms()])?;
            w.update("chat_threads", &t.id, serde_json::json!({"item": true}))
        })?;
    }
    Ok(chats.len())
}

const MSG_SELECT: &str = "SELECT m.id, m.thread_id, m.role, m.author_actor_id, a.name, m.body_md, m.run_id, m.tool_name, m.tool_json, m.created_at, m.meta_json,
    m.kind, m.task_ids_json, m.answers_json, m.answered_at, m.dismissed_at
    FROM chat_messages m LEFT JOIN actors a ON a.id = m.author_actor_id";

fn msg_row(r: &rusqlite::Row) -> rusqlite::Result<ChatMessage> {
    // HT-11: every message row a query reads is counted (`Db::message_rows_read`)
    crate::db::count_message_rows(1);
    let (tool, meta): (Option<String>, Option<String>) = (r.get(8)?, r.get(10)?);
    let meta: Option<Value> = meta.and_then(|t| serde_json::from_str(&t).ok());
    let body_md: Option<String> = r.get(5)?;
    let item = match r.get::<_, Option<String>>(11)? {
        None => None,
        Some(kind) => {
            let list = |json: String| serde_json::from_str::<Vec<String>>(&json).unwrap_or_default();
            let title = meta.as_ref().and_then(|m| m.get("title")).and_then(Value::as_str).map(str::to_string)
                .unwrap_or_else(|| title_from(body_md.as_deref().unwrap_or_default()));
            let (answered_at, dismissed_at): (Option<i64>, Option<i64>) = (r.get(14)?, r.get(15)?);
            // HT-81: from its meta, beside its title. Only the one who asked closes it (`close_item`), so it is who closed it: by
            // its name now, else as it was then.
            let recommended = meta.as_ref().and_then(|m| m.get(RECOMMENDED)).and_then(Value::as_i64);
            let author: Option<String> = r.get(4)?;
            let closed = meta.as_ref().and_then(|m| m.get(CLOSED)).filter(|c| c.is_object()).map(|c| Closed {
                by: author.filter(|a| !a.is_empty()).or_else(|| c.get("name").and_then(Value::as_str).map(str::to_string)).unwrap_or_default(),
                reason: c.get("reason").and_then(Value::as_str).unwrap_or_default().to_string(),
            });
            let questions = meta.as_ref().and_then(|m| m.get(QUESTIONS)).and_then(|q| serde_json::from_value(q.clone()).ok()).unwrap_or_default();
            Some(Ask { kind, title, task_ids: list(r.get(12)?), tasks: vec![], answers: list(r.get(13)?), answered_at, dismissed_at,
                       waiting: answered_at.is_none() && dismissed_at.is_none(), recommended, closed, questions })
        }
    };
    Ok(ChatMessage { id: r.get(0)?, thread_id: r.get(1)?, role: r.get(2)?, author_id: r.get(3)?, author_name: r.get(4)?, body_md,
                     run_id: r.get(6)?, tool_name: r.get(7)?, tool: tool.and_then(|t| serde_json::from_str(&t).ok()), created_at: r.get(9)?,
                     meta, files: vec![], item })
}

/// In the order they were written, each with its files.
pub fn messages(db: &Db, thread_id: &str) -> Result<Vec<ChatMessage>> {
    db.read(|c| {
        let mut st = c.prepare(&format!("{MSG_SELECT} WHERE m.thread_id=?1 AND m.deleted_at IS NULL ORDER BY m.rowid"))?;
        let mut msgs = st.query_map([thread_id], msg_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        // One look for the whole chat: most messages carry no files.
        let mut by_message: std::collections::HashMap<String, Vec<FileRow>> = std::collections::HashMap::new();
        let mut fs = c.prepare(&format!(
            "SELECT owner_id, {} FROM files WHERE owner_type = ?1 AND deleted_at IS NULL
               AND owner_id IN (SELECT id FROM chat_messages WHERE thread_id = ?2) ORDER BY created_at, rowid", files::ROW_COLS))?;
        for found in fs.query_map([FILE_OWNER, thread_id], |r| {
            let owner: String = r.get(0)?;
            Ok((owner, FileRow { id: r.get(1)?, name: r.get(2)?, mime: r.get(3)?, size_bytes: r.get(4)?, sha256: r.get(5)?, created_at: r.get(6)? }))
        })? {
            let (owner, f) = found?;
            by_message.entry(owner).or_default().push(f);
        }
        for m in &mut msgs {
            if let Some(f) = by_message.remove(&m.id) {
                m.files = f;
            }
        }
        with_item_tasks(c, &mut msgs)?;
        Ok(msgs)
    })
}

/// HT-11: the last `limit` messages of a chat (every kind: yours, the Chief's, tool calls and notes), in the order they were
/// written, deleted ones left out, each with its files, as `messages` gives them. A turn reads the conversation before it
/// with this, and a new session's hand-over: the main chat goes on for months, so they don't read the whole of it.
pub fn recent(db: &Db, thread_id: &str, limit: usize) -> Result<Vec<ChatMessage>> {
    db.read(|c| {
        let mut st = c.prepare_cached(&format!("{MSG_SELECT} WHERE m.thread_id=?1 AND m.deleted_at IS NULL ORDER BY m.rowid DESC LIMIT ?2"))?;
        let mut msgs = st.query_map(rusqlite::params![thread_id, limit as i64], msg_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        msgs.reverse();
        with_files(c, &mut msgs)?;
        with_item_tasks(c, &mut msgs)?;
        Ok(msgs)
    })
}

/// HT-11: the messages `ids` of a chat, in the order they were written, deleted ones and those of other chats left out, each
/// with its files, as `messages` gives them: a turn's own messages, without reading the rest of the chat.
pub fn messages_by_id(db: &Db, thread_id: &str, ids: &[String]) -> Result<Vec<ChatMessage>> {
    if ids.is_empty() {
        return Ok(vec![]);
    }
    db.read(|c| {
        // `+m.thread_id`: SQLite finds them by id, never by walking the chat's index
        let mut st = c.prepare_cached(&format!("{MSG_SELECT} WHERE m.id IN (SELECT value FROM json_each(?2)) AND +m.thread_id=?1 AND m.deleted_at IS NULL
                                                ORDER BY m.rowid"))?;
        let mut msgs = st.query_map(rusqlite::params![thread_id, serde_json::to_string(ids)?], msg_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        with_files(c, &mut msgs)?;
        with_item_tasks(c, &mut msgs)?;
        Ok(msgs)
    })
}

/// HT-45: the messages a run wrote in a chat (its texts, tool calls, what it asked and its notes), in the order written, deleted
/// ones left out: one turn of a Coordinator, without reading the rest of its thread.
pub fn run_messages(db: &Db, thread_id: &str, run_id: &str) -> Result<Vec<ChatMessage>> {
    db.read(|c| {
        let mut st = c.prepare_cached(&format!("{MSG_SELECT} WHERE m.thread_id=?1 AND m.run_id=?2 AND m.deleted_at IS NULL ORDER BY m.rowid"))?;
        let mut msgs = st.query_map(rusqlite::params![thread_id, run_id], msg_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        with_item_tasks(c, &mut msgs)?;
        Ok(msgs)
    })
}

/// HT-11: your messages in the chat (sent, not deleted) whose text holds one of `needles` (empty ones are skipped), in the
/// order written: only those are read, not the whole chat.
pub fn user_messages_holding(db: &Db, thread_id: &str, needles: &[&str]) -> Result<Vec<ChatMessage>> {
    let needles: Vec<&str> = needles.iter().copied().filter(|n| !n.is_empty()).collect();
    if needles.is_empty() {
        return Ok(vec![]);
    }
    db.read(|c| {
        let mut st = c.prepare_cached(&format!("{MSG_SELECT} WHERE m.thread_id=?1 AND m.deleted_at IS NULL AND m.role = 'user'
                                                AND EXISTS (SELECT 1 FROM json_each(?2) j WHERE instr(m.body_md, j.value) > 0) ORDER BY m.rowid"))?;
        let mut msgs = st.query_map(rusqlite::params![thread_id, serde_json::to_string(&needles)?], msg_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        with_item_tasks(c, &mut msgs)?;
        Ok(msgs)
    })
}

/// HT-11: whether the chat has a message of yours or of the Chief's with text before the message `before` (its id; None: at
/// all), deleted ones left out: one look, not a read of the chat. HT-73: a summary of the boards isn't one.
pub fn has_conversation(db: &Db, thread_id: &str, before: Option<&str>) -> Result<bool> {
    db.read(|c| {
        let at: i64 = match before {
            Some(id) => c.query_row("SELECT rowid FROM chat_messages WHERE id=?1 AND thread_id=?2", [id, thread_id], |r| r.get(0)).optional()?
                .unwrap_or(i64::MAX),
            None => i64::MAX,
        };
        Ok(c.query_row("SELECT EXISTS(SELECT 1 FROM chat_messages WHERE thread_id=?1 AND deleted_at IS NULL AND role IN ('user', 'agent') AND rowid < ?2
                                       AND json_extract(meta_json, '$.kind') IS NOT ?3)",
                       rusqlite::params![thread_id, at, crate::board_summary::KIND], |r| r.get(0))?)
    })
}

/// GA-420: how many messages a page of a chat holds when none is asked for (`messages_page`), and at most.
pub const PAGE: usize = 100;
pub const PAGE_MAX: usize = 500;
/// GA-420: about how large (bytes of JSON) a page may be, so that on another computer's workspace it goes as one session
/// message (at most 1 MiB of JSON; a larger answer goes as a blob): a page of large messages (tool calls with a long
/// input) holds fewer than asked, at least one.
pub const PAGE_BYTES: usize = 768 * 1024;

/// GA-420: a page of a chat's messages (`messages_page`), so a long chat opens without all of its messages.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessagesPage {
    /// In the order they were written, deleted ones left out, each with its files: as `messages` gives them.
    pub messages: Vec<ChatMessage>,
    /// The chat has messages before the first one in `messages`.
    pub has_earlier: bool,
    /// The chat has messages after the last one in `messages`.
    pub has_later: bool,
    /// Without `before`: the cards the Chief's messages link anywhere in the chat (`linked_cards`), so the Board tab marks
    /// them (GA-298) also when their message isn't on the page. Empty with `before`.
    pub linked_cards: Vec<String>,
    /// Without `before`: each tool message in the chat whose result put a card on the waiting-for-OK hold (`hold_of`), so
    /// the card shows under its answer (GA-312) also when that answer isn't on the page. Empty with `before`.
    pub held: Vec<ChatMessage>,
}

/// GA-420: a page of a chat's messages, in the order they were written, deleted ones left out, each with its files (as
/// `messages` gives them): with neither `before` nor `after` the newest `limit`; with `before` (a message's id) the `limit`
/// written just before it; with `after` the first `limit` written after it. `limit`: 100 when None, at most 500 (and at
/// least 1); fewer when they would be over `PAGE_BYTES` together, and then `has_earlier` (`has_later` with `after`) says
/// there are more. A chat without messages, or one that doesn't exist, gives an empty page, as `messages` gives an empty
/// list; a `before` or `after` that isn't a message of the chat, or both at once, are refused.
pub fn messages_page(db: &Db, thread_id: &str, limit: Option<usize>, before: Option<&str>, after: Option<&str>) -> Result<MessagesPage> {
    if before.is_some() && after.is_some() {
        return Err(Error::Invalid("A page of a chat is the messages before one message or after it, not both.".into()));
    }
    let n = limit.unwrap_or(PAGE).clamp(1, PAGE_MAX);
    db.read(|c| {
        // a message's place in the chat (its rowid), also a deleted one's; one of another chat isn't
        let place = |id: &str| -> Result<i64> {
            c.query_row("SELECT rowid FROM chat_messages WHERE id=?1 AND thread_id=?2", [id, thread_id], |r| r.get(0)).optional()?
                .ok_or_else(|| Error::NotFound(format!("message {id}")))
        };
        // whether the chat has a message (not deleted) whose place is `op` `at`
        let any = |op: &str, at: i64| -> Result<bool> {
            Ok(c.query_row(&format!("SELECT EXISTS(SELECT 1 FROM chat_messages WHERE thread_id=?1 AND deleted_at IS NULL AND rowid {op} ?2)"),
                           rusqlite::params![thread_id, at], |r| r.get(0))?)
        };
        // the page's messages from where it starts on, one more than asked to see whether there are more that way
        let (op, at, newest_first) = match (before, after) {
            (Some(id), _) => ("<", place(id)?, true),
            (_, Some(id)) => (">", place(id)?, false),
            _ => ("<=", i64::MAX, true),
        };
        let mut st = c.prepare(&format!("{MSG_SELECT} WHERE m.thread_id=?1 AND m.deleted_at IS NULL AND m.rowid {op} ?2 ORDER BY m.rowid {} LIMIT ?3",
                                        if newest_first { "DESC" } else { "ASC" }))?;
        let mut msgs = st.query_map(rusqlite::params![thread_id, at, n as i64 + 1], msg_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        with_files(c, &mut msgs)?;
        with_item_tasks(c, &mut msgs)?;
        let (linked_cards, held) = if before.is_some() { (vec![], vec![]) } else { (chat_linked_cards(c, thread_id)?, chat_holds(c, thread_id)?) };
        // as many as fit in the page's bytes beside the chat's cards and holds, at least one
        let mut room = PAGE_BYTES.saturating_sub(json_len(&linked_cards) + json_len(&held));
        let fit = msgs.iter().take(n).enumerate().take_while(|(i, m)| {
            let len = json_len(m);
            let fits = *i == 0 || len <= room;
            room = room.saturating_sub(len);
            fits
        }).count();
        let more = msgs.len() > fit;
        msgs.truncate(fit);
        let (has_earlier, has_later) = match (before, after) {
            // nothing lies between the page and `before`, which is later than the page
            (Some(_), _) => (more, any(">=", at)?),
            (_, Some(_)) => (any("<=", at)?, more),
            _ => (more, false),
        };
        if newest_first {
            msgs.reverse();
        }
        Ok(MessagesPage { messages: msgs, has_earlier, has_later, linked_cards, held })
    })
}

/// HT-27: how many messages a page opened at a message (`messages_around`) holds on each side of it when none is asked for,
/// and at most.
pub const AROUND: usize = 50;
pub const AROUND_MAX: usize = PAGE_MAX / 2;

/// HT-27: a page of a chat opened at the message `around` (its id), so the chat can open at a search hit: that message with
/// the `limit` written just before it and the `limit` written just after it (50 when None, at most 250, at least 1), in the
/// order written, deleted ones left out, each with its files (as `messages` gives them), and the chat's linked cards and holds
/// as the newest page has them. Fewer when they would be over `PAGE_BYTES` together: the message itself always, then the
/// nearest on each side in turn while they fit. `has_earlier` and `has_later` say whether the chat has more before and after
/// the page. A deleted `around` opens the chat at its place, without it; one that isn't a message of the chat is refused.
pub fn messages_around(db: &Db, thread_id: &str, around: &str, limit: Option<usize>) -> Result<MessagesPage> {
    let n = limit.unwrap_or(AROUND).clamp(1, AROUND_MAX);
    db.read(|c| {
        let at: i64 = c.query_row("SELECT rowid FROM chat_messages WHERE id=?1 AND thread_id=?2", [around, thread_id], |r| r.get(0)).optional()?
            .ok_or_else(|| Error::NotFound(format!("message {around}")))?;
        // the messages on one side of it, nearest first, one more than asked to see whether there are more
        let side = |op: &str, order: &str, limit: usize| -> Result<Vec<ChatMessage>> {
            let mut st = c.prepare_cached(&format!(
                "{MSG_SELECT} WHERE m.thread_id=?1 AND m.deleted_at IS NULL AND m.rowid {op} ?2 ORDER BY m.rowid {order} LIMIT ?3"))?;
            Ok(st.query_map(rusqlite::params![thread_id, at, limit as i64], msg_row)?.collect::<rusqlite::Result<Vec<_>>>()?)
        };
        let (mut earlier, mut itself, mut later) = (side("<", "DESC", n + 1)?, side("=", "ASC", 1)?, side(">", "ASC", n + 1)?);
        for msgs in [&mut earlier, &mut itself, &mut later] {
            with_files(c, msgs)?;
            with_item_tasks(c, msgs)?;
        }
        let (linked_cards, held) = (chat_linked_cards(c, thread_id)?, chat_holds(c, thread_id)?);
        // the message itself, then the nearest on each side in turn, as many as fit in the page's bytes beside the chat's
        // cards and holds; a side stops at the first that doesn't, so the page has no gaps
        let mut room = PAGE_BYTES.saturating_sub(json_len(&linked_cards) + json_len(&held) + itself.iter().map(json_len).sum::<usize>());
        let mut any = !itself.is_empty();
        let (mut e, mut l) = (0, 0);
        let (mut e_open, mut l_open) = (true, true);
        while e_open || l_open {
            for (msgs, taken, open) in [(&earlier, &mut e, &mut e_open), (&later, &mut l, &mut l_open)] {
                if !*open {
                    continue;
                }
                let Some(m) = msgs.get(*taken).filter(|_| *taken < n) else {
                    *open = false;
                    continue;
                };
                let len = json_len(m);
                if any && len > room {
                    *open = false;
                    continue;
                }
                room = room.saturating_sub(len);
                *taken += 1;
                any = true;
            }
        }
        let (has_earlier, has_later) = (earlier.len() > e, later.len() > l);
        let mut msgs: Vec<ChatMessage> = earlier.into_iter().take(e).collect();
        msgs.reverse();
        msgs.extend(itself);
        msgs.extend(later.into_iter().take(l));
        Ok(MessagesPage { messages: msgs, has_earlier, has_later, linked_cards, held })
    })
}

/// How many bytes of JSON `v` is.
fn json_len<T: Serialize + ?Sized>(v: &T) -> usize {
    struct Count(usize);
    impl std::io::Write for Count {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0 += b.len();
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut n = Count(0);
    serde_json::to_writer(&mut n, v).map(|_| n.0).unwrap_or(0)
}

/// Each message's files, as `messages` gives them: in the order they were added.
fn with_files(c: &rusqlite::Connection, msgs: &mut [ChatMessage]) -> Result<()> {
    if msgs.is_empty() {
        return Ok(());
    }
    let ids = Value::from(msgs.iter().map(|m| m.id.clone()).collect::<Vec<_>>()).to_string();
    let mut by_message: HashMap<String, Vec<FileRow>> = HashMap::new();
    let mut fs = c.prepare(&format!(
        "SELECT owner_id, {} FROM files WHERE owner_type = ?1 AND deleted_at IS NULL
           AND owner_id IN (SELECT value FROM json_each(?2)) ORDER BY created_at, rowid", files::ROW_COLS))?;
    for found in fs.query_map([FILE_OWNER, ids.as_str()], |r| {
        let owner: String = r.get(0)?;
        Ok((owner, FileRow { id: r.get(1)?, name: r.get(2)?, mime: r.get(3)?, size_bytes: r.get(4)?, sha256: r.get(5)?, created_at: r.get(6)? }))
    })? {
        let (owner, f) = found?;
        by_message.entry(owner).or_default().push(f);
    }
    for m in msgs {
        if let Some(f) = by_message.remove(&m.id) {
            m.files = f;
        }
    }
    Ok(())
}

/// GA-420: the cards the Chief's messages link anywhere in a chat (`MessagesPage::linked_cards`): of its messages that
/// aren't yours, a tool's or a system note, in the order written, each card once, as the Chat page's `linkedCards()`
/// (src/lib/chatOpen.ts) finds them in those messages' text.
/// HT-11: read from `chat_cards`, kept as each message is written (`keep_cards`), so no message is read for them.
fn chat_linked_cards(c: &rusqlite::Connection, thread_id: &str) -> Result<Vec<String>> {
    let mut st = c.prepare_cached("SELECT task_id FROM chat_cards WHERE thread_id=?1 AND kind='link' GROUP BY task_id ORDER BY min(rowid)")?;
    Ok(st.query_map([thread_id], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<_>>()?)
}

/// GA-420: the cards a text (Markdown) links with task chips, added to `out` in order, each once, in upper case: as
/// `linkedCards()` in src/lib/chatOpen.ts finds them, with `ITEM_LINK_SOURCE` and `parseItemUrl` of src/lib/itemLinks.ts.
/// A link is `[text](hersir:task/GA-12)`, or `gizai:` before GA-434 (`ITEM_LINK_SCHEMES`): its text one character or
/// more, where a backslash takes the character after it along (not a line's end) and there is no other `]` or line
/// break; its target has no parentheses or spaces, and for a card no `/`, `?` or `#` either. The card is the target
/// decoded (as it is when that fails), without spaces around it, in upper case.
pub fn linked_cards_in(md: &str, out: &mut Vec<String>) {
    if !md.contains("hersir:task/") && !md.contains("gizai:task/") {
        return;
    }
    let mut i = 0;
    while let Some(found) = md[i..].find('[') {
        let start = i + found;
        match item_link_at(md, start) {
            Some((end, kind, target)) => {
                if kind == "task"
                    && let Some(id) = task_key(target)
                    && !out.contains(&id)
                {
                    out.push(id);
                }
                i = end;
            }
            None => i = start + 1,
        }
    }
}

/// The kinds a link to a Hersir item names (`ITEM_KINDS` in src/lib/itemLinks.ts).
pub const ITEM_KINDS: [&str; 6] = ["task", "project", "client", "agent", "person", "doc"];

/// What a link to a Hersir item starts with (`[GA-12 - Fix the login](hersir:task/GA-12)`): `hersir:`, which the Chief
/// and the @ picker write since GA-434, and `gizai:`, which they wrote before, so older messages keep their links. Every
/// reader takes both (`ITEM_LINK_SOURCE` and `parseItemUrl` in src/lib/itemLinks.ts too).
pub const ITEM_LINK_SCHEMES: [&str; 2] = ["hersir:", "gizai:"];

/// JavaScript's white space (its `\s` and what `trim()` takes off), which the Chat page's patterns use.
fn js_space(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}'
        | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}

/// A link to a Hersir item (`ITEM_LINK_SCHEMES`) that starts at `start` (a `[`): where it ends, its kind and its target.
/// None when no link starts there.
fn item_link_at(md: &str, start: usize) -> Option<(usize, &'static str, &str)> {
    let text = &md[start + 1..];
    let mut chars = text.char_indices();
    let mut written = 0;
    let close = loop {
        let (at, ch) = chars.next()?;
        match ch {
            ']' => break start + 1 + at,
            '\n' => return None,
            // a backslash takes the next character along, but not a line's end
            '\\' => match chars.next() {
                Some((_, '\n' | '\r' | '\u{2028}' | '\u{2029}')) | None => return None,
                Some(_) => written += 1,
            },
            _ => written += 1,
        }
    };
    if written == 0 {
        return None;
    }
    let after = md[close + 1..].strip_prefix('(')?;
    let rest = ITEM_LINK_SCHEMES.into_iter().find_map(|scheme| after.strip_prefix(scheme))?;
    let kind = ITEM_KINDS.into_iter().find(|k| rest.strip_prefix(k).is_some_and(|r| r.starts_with('/')))?;
    let target_at = md.len() - rest.len() + kind.len() + 1;
    let target = &md[target_at..];
    let len = target.find(|ch: char| ch == '(' || ch == ')' || js_space(ch)).unwrap_or(target.len());
    if len == 0 || !target[len..].starts_with(')') {
        return None;
    }
    Some((target_at + len + 1, kind, &target[..len]))
}

/// The card a task link's target names (`parseItemUrl`, then trimmed and in upper case), or None.
fn task_key(target: &str) -> Option<String> {
    if target.is_empty() || target.contains(|ch: char| ch == '/' || ch == '?' || ch == '#' || js_space(ch)) {
        return None;
    }
    let key = decode_uri_component(target).unwrap_or_else(|| target.to_string());
    let id = key.trim_matches(js_space).to_uppercase();
    (!id.is_empty()).then_some(id)
}

/// JavaScript's `decodeURIComponent`: each `%` and two hex digits is a byte, and the bytes are UTF-8. None where it fails.
fn decode_uri_component(s: &str) -> Option<String> {
    if !s.contains('%') {
        return Some(s.to_string());
    }
    let b = s.as_bytes();
    let hex = |at: usize| b.get(at).and_then(|&x| (x as char).to_digit(16));
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            out.push((hex(i + 1)? * 16 + hex(i + 2)?) as u8);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// GA-433: how a chat's tool messages name Hersir's own tools: `mcp__hersir__<tool>`, and `mcp__gizai__<tool>` in messages
/// from before GA-433, when Hersir's server in the Chief's MCP config was called gizai (`PREFIXES` in src/lib/chat.ts).
pub const OWN_TOOL_PREFIXES: [&str; 2] = ["mcp__hersir__", "mcp__gizai__"];

/// GA-433: the tool of Hersir's own that a chat's tool message names (`OWN_TOOL_PREFIXES`), without its prefix:
/// `mcp__hersir__create_task` and `mcp__gizai__create_task` both give `create_task`. None for any other tool.
pub fn own_tool(name: &str) -> Option<&str> {
    OWN_TOOL_PREFIXES.iter().find_map(|p| name.strip_prefix(p))
}

/// The tools whose result says that they put a card on the waiting-for-OK hold (`HOLDING` in src/lib/pending.ts), by
/// both their names (`OWN_TOOL_PREFIXES`).
const HOLDING: [&str; 6] = ["mcp__hersir__create_task", "mcp__hersir__move_task", "mcp__hersir__update_task",
                            "mcp__gizai__create_task", "mcp__gizai__move_task", "mcp__gizai__update_task"];

/// GA-420: each tool message in a chat whose result put a card on the waiting-for-OK hold, in the order written
/// (`MessagesPage::held`, `hold_of`).
/// HT-11: only the messages `chat_cards` names as holds are read, not the whole chat.
fn chat_holds(c: &rusqlite::Connection, thread_id: &str) -> Result<Vec<ChatMessage>> {
    // `+m.thread_id`: SQLite finds them by id, never by walking the chat's index
    let mut st = c.prepare_cached(&format!("{MSG_SELECT} WHERE m.id IN (SELECT message_id FROM chat_cards WHERE thread_id=?1 AND kind='hold')
                                             AND +m.thread_id=?1 AND m.deleted_at IS NULL ORDER BY m.rowid"))?;
    let msgs = st.query_map([thread_id], msg_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(msgs.iter().filter_map(hold_of).collect())
}

/// HT-11: each tool message in the chat whose result put a card on the waiting-for-OK hold, in the order written, as a page
/// gives them (`MessagesPage::held`): read from `chat_cards`, not from the whole chat.
pub fn held_calls(db: &Db, thread_id: &str) -> Result<Vec<ChatMessage>> {
    db.read(|c| chat_holds(c, thread_id))
}

/// HT-11: the card a tool message's result put on the waiting-for-OK hold (its id), as `hold_of` finds it; None for any other.
fn held_card(m: &ChatMessage) -> Option<String> {
    let kept = hold_of(m)?;
    let result: Value = serde_json::from_str(kept.tool.as_ref()?.get("result")?.as_str()?).ok()?;
    Some(result.pointer("/task/id")?.as_str()?.to_string())
}

/// HT-11: the rows of `chat_cards` for a message as it is now: the cards it links (the Chief's messages, as
/// `chat_linked_cards` read them before: not yours, a tool's or a note), or the card its result put on hold (`held_card`).
/// Its rows from before go first, so a tool's result written later (`set_tool_result`) counts as it is then.
fn keep_cards(c: &rusqlite::Connection, m: &ChatMessage) -> Result<()> {
    c.execute("DELETE FROM chat_cards WHERE message_id=?1", [&m.id])?;
    let mut rows: Vec<(String, &str)> = vec![];
    if !["user", "tool", "system"].contains(&m.role.as_str()) && let Some(body) = &m.body_md {
        let mut linked = vec![];
        linked_cards_in(body, &mut linked);
        rows.extend(linked.into_iter().map(|id| (id, "link")));
    }
    if let Some(card) = held_card(m) {
        rows.push((card, "hold"));
    }
    let mut st = c.prepare_cached("INSERT OR IGNORE INTO chat_cards(thread_id, task_id, message_id, kind) VALUES (?1, ?2, ?3, ?4)")?;
    for (task, kind) in rows {
        st.execute(rusqlite::params![m.thread_id, task, m.id, kind])?;
    }
    Ok(())
}

/// HT-11, once, in migration 0029: `chat_cards` gets the cards of the messages there are, in the order they were written: the
/// Chief's messages that link a card and the calls of the tools that put one on hold, deleted ones left out.
pub(crate) fn fill_chat_cards(tx: &rusqlite::Transaction) -> rusqlite_migration::HookResult {
    let msgs: Vec<ChatMessage> = {
        let mut st = tx.prepare(&format!("{MSG_SELECT} WHERE m.deleted_at IS NULL AND (
            (m.role NOT IN ('user', 'tool', 'system') AND (instr(m.body_md, 'hersir:task/') > 0 OR instr(m.body_md, 'gizai:task/') > 0))
            OR (m.role = 'tool' AND m.tool_name IN ('{}') AND instr(m.tool_json, 'on_hold') > 0)) ORDER BY m.rowid", HOLDING.join("', '")))?;
        st.query_map([], msg_row)?.collect::<rusqlite::Result<_>>()?
    };
    for m in &msgs {
        keep_cards(tx, m).map_err(|e| rusqlite_migration::HookError::Hook(e.to_string()))?;
    }
    Ok(())
}

/// Whether JavaScript counts a JSON value as true.
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// GA-420: a tool message whose result put a card on the waiting-for-OK hold, as the Chat page's `heldCards()`
/// (src/lib/pending.ts) finds them: a create_task, move_task or update_task of Hersir's that didn't fail, whose result (JSON)
/// has `on_hold` and its card's `task.id`. It keeps only what `heldCards()` reads, so a chat's holds stay small: its tool
/// is the call's `id`, `isError` false and a `result` with only `on_hold` and the card's `id`, `identifier` and `hold_at`,
/// without the call's input. None for any other message.
fn hold_of(m: &ChatMessage) -> Option<ChatMessage> {
    if m.role != "tool" || !HOLDING.contains(&m.tool_name.as_deref()?) {
        return None;
    }
    let tool = m.tool.as_ref()?;
    if tool.get("isError").is_some_and(truthy) {
        return None;
    }
    let result: Value = serde_json::from_str(tool.get("result")?.as_str()?).ok()?;
    let on_hold = result.get("on_hold")?.as_str()?;
    let task = result.get("task")?;
    let mut card = serde_json::json!({ "id": task.get("id")?.as_str()? });
    if let Some(identifier) = task.get("identifier").filter(|v| v.is_string()) {
        card["identifier"] = identifier.clone();
    }
    if let Some(at) = task.get("hold_at").filter(|v| v.is_number()) {
        card["hold_at"] = at.clone();
    }
    let mut kept = serde_json::json!({ "result": serde_json::json!({ "on_hold": on_hold, "task": card }).to_string(), "isError": false });
    if let Some(call) = tool.get("id") {
        kept["id"] = call.clone();
    }
    Some(ChatMessage { tool: Some(kept), files: vec![], ..m.clone() })
}

/// The files you added to your messages in a chat (sent ones, not those still queued), oldest first.
/// HT-11: read from the files, not from every message of the chat.
pub fn thread_files(db: &Db, thread_id: &str) -> Result<Vec<FileRow>> {
    db.read(|c| {
        let mut fs = c.prepare_cached(&format!(
            "SELECT {} FROM files f JOIN chat_messages m ON m.id = f.owner_id
             WHERE f.owner_type = ?1 AND f.deleted_at IS NULL AND m.thread_id = ?2 AND m.role = 'user' AND m.deleted_at IS NULL
             ORDER BY m.rowid, f.created_at, f.rowid", files::ROW_COLS.split(',').map(|c| format!("f.{}", c.trim())).collect::<Vec<_>>().join(", ")))?;
        Ok(fs.query_map([FILE_OWNER, thread_id], |r| Ok(FileRow { id: r.get(0)?, name: r.get(1)?, mime: r.get(2)?, size_bytes: r.get(3)?,
                                                                   sha256: r.get(4)?, created_at: r.get(5)? }))?
            .collect::<rusqlite::Result<_>>()?)
    })
}

fn get_message(c: &rusqlite::Connection, id: &str) -> Result<ChatMessage> {
    let mut m = c.query_row(&format!("{MSG_SELECT} WHERE m.id=?1"), [id], msg_row).optional()?.ok_or_else(|| Error::NotFound(format!("message {id}")))?;
    m.files = files::of_owner(c, FILE_OWNER, id)?;
    with_item_tasks(c, std::slice::from_mut(&mut m))?;
    Ok(m)
}

/// One message, deleted ones included.
pub fn message(db: &Db, id: &str) -> Result<ChatMessage> {
    db.read(|c| get_message(c, id))
}

/// Saves a message and moves its thread to the top of the list. HT-7: one of yours that answers an item (`answer_meta`)
/// marks it answered in the same write, and isn't saved when that item can't be answered there (`can_answer`).
pub fn add_message(db: &Db, m: NewMessage) -> Result<ChatMessage> {
    db.write(m.author_id.as_deref(), |w| {
        if m.role == "user" {
            mark_answered(w, &m.thread_id, m.meta.as_ref())?;
        }
        let id = insert_message(w, &m)?;
        get_message(w.conn(), &id)
    })
}

/// HT-45: saves `msgs` (none of them yours) one after the other in one write, so no other message comes between them: a
/// Coordinator's answer in the main chat, with the tool messages of its blocks under it. All or none.
pub fn add_messages(db: &Db, msgs: &[NewMessage]) -> Result<Vec<ChatMessage>> {
    if msgs.is_empty() {
        return Ok(vec![]);
    }
    if msgs.iter().any(|m| m.role == "user") {
        return Err(Error::Invalid("add_messages saves no message of yours".into()));
    }
    db.write(msgs[0].author_id.as_deref(), |w| {
        let ids = msgs.iter().map(|m| insert_message(w, m)).collect::<Result<Vec<_>>>()?;
        ids.iter().map(|id| get_message(w.conn(), id)).collect()
    })
}

/// `add_message` inside a write. Returns the new message's id.
pub(crate) fn insert_message(w: &Writer, m: &NewMessage) -> Result<String> {
    if !["user", "agent", "tool", "system"].contains(&m.role.as_str()) {
        return Err(Error::Invalid(format!("a chat message is from the user, the agent, a tool or the system, not {}", m.role)));
    }
    let c = w.conn();
    let now = ids::now_ms();
    let id = m.id.clone().unwrap_or_else(ids::new_id);
    let n = c.execute("UPDATE chat_threads SET updated_at=?2 WHERE id=?1 AND deleted_at IS NULL", rusqlite::params![m.thread_id, now])?;
    if n == 0 {
        return Err(Error::NotFound(format!("chat {}", m.thread_id)));
    }
    if m.role == "user" {
        // You answered a Chief chat: it leaves the Inbox.
        c.execute("UPDATE chat_threads SET answered_at=?2 WHERE id=?1 AND kind IS NOT NULL AND answered_at IS NULL", rusqlite::params![m.thread_id, now])?;
    }
    c.execute(
        "INSERT INTO chat_messages(id, created_at, thread_id, role, author_actor_id, body_md, run_id, tool_name, tool_json, meta_json)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        rusqlite::params![id, now, m.thread_id, m.role, m.author_id, m.body_md, m.run_id, m.tool_name, m.tool.as_ref().map(Value::to_string),
                          m.meta.as_ref().map(Value::to_string)],
    )?;
    w.insert("chat_messages", &id, serde_json::json!({"thread": m.thread_id, "role": m.role}))?;
    for b in &m.files {
        files::insert(w, m.author_id.as_deref(), FILE_OWNER, &id, b)?;
    }
    // HT-11: the cards it links, or the card its result put on hold, go in chat_cards (`keep_cards`)
    let links = m.body_md.as_deref().is_some_and(|b| b.contains("hersir:task/") || b.contains("gizai:task/"));
    let holds = m.tool_name.as_deref().is_some_and(|t| HOLDING.contains(&t)) && m.tool.as_ref().is_some_and(|t| t.get("result").is_some());
    if links || holds {
        keep_cards(c, &ChatMessage { id: id.clone(), thread_id: m.thread_id.clone(), role: m.role.clone(), author_id: None, author_name: None,
                                     body_md: m.body_md.clone(), run_id: None, tool_name: m.tool_name.clone(), tool: m.tool.clone(), created_at: now,
                                     meta: None, files: vec![], item: None })?;
    }
    Ok(id)
}

/// Adds a tool call's result to its message.
pub fn set_tool_result(db: &Db, message_id: &str, text: &str, is_error: bool) -> Result<ChatMessage> {
    db.write(None, |w| {
        let c = w.conn();
        let mut msg = get_message(c, message_id)?;
        let mut tool = msg.tool.take().unwrap_or_else(|| serde_json::json!({}));
        tool["result"] = Value::String(text.to_string());
        tool["isError"] = Value::Bool(is_error);
        c.execute("UPDATE chat_messages SET tool_json=?2 WHERE id=?1", rusqlite::params![message_id, tool.to_string()])?;
        w.update("chat_messages", message_id, serde_json::json!({"tool_result": true, "is_error": is_error}))?;
        let msg = get_message(c, message_id)?;
        // HT-11: a hold its result put on a card goes in chat_cards, and one a result before it put there goes
        keep_cards(c, &msg)?;
        Ok(msg)
    })
}

/// After a turn: the session to resume next time and its cumulative totals.
pub fn record_session(db: &Db, thread_id: &str, session_id: &str, totals: Totals) -> Result<()> {
    db.write(None, |w| {
        w.conn().execute(
            "UPDATE chat_threads SET session_id=?2, cost_usd_micros=?3, input_tokens=?4, output_tokens=?5 WHERE id=?1",
            rusqlite::params![thread_id, session_id, totals.cost_usd_micros, totals.input_tokens, totals.output_tokens],
        )?;
        Ok(())
    })
}

/// `record_session` for a session on `cli` (a coding CLI's id): only that CLI's account can resume it.
pub fn record_session_on(db: &Db, thread_id: &str, session_id: &str, cli: &str, totals: Totals) -> Result<()> {
    db.write(None, |w| {
        w.conn().execute(
            "UPDATE chat_threads SET session_id=?2, session_cli=?3, cost_usd_micros=?4, input_tokens=?5, output_tokens=?6 WHERE id=?1",
            rusqlite::params![thread_id, session_id, cli, totals.cost_usd_micros, totals.input_tokens, totals.output_tokens],
        )?;
        Ok(())
    })
}

/// Forgets the thread's session (it can't be resumed): the next turn starts a new one.
pub fn reset_session(db: &Db, thread_id: &str) -> Result<()> {
    db.write(None, |w| {
        w.conn().execute("UPDATE chat_threads SET session_id=NULL, session_cli=NULL, cost_usd_micros=0, input_tokens=0, output_tokens=0,
                          session_at=NULL, session_context=NULL, session_window=NULL, told_day=NULL, told_memory=NULL WHERE id=?1", [thread_id])?;
        Ok(())
    })
}

/// HT-11 (A11): a chat's CLI session after its last answer, and what it was last told in a message (the Chief's system prompt
/// stays the same from turn to turn, so the CLI's prompt cache holds).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionState {
    /// When its last answer ended (Unix ms); None: no answer recorded yet.
    pub at: Option<i64>,
    /// How many tokens its context held after that answer (its last call to the model: input, cache and output).
    pub context_tokens: Option<i64>,
    /// How many tokens the model has room for (its context window).
    pub window: Option<i64>,
    /// The date (YYYY-MM-DD, UTC) a message last told it.
    pub told_day: Option<String>,
    /// The fingerprint of the Memory block a message last gave it.
    pub told_memory: Option<String>,
    /// HT-88: the fingerprint of the AGENTS.md a message last gave a Coordinator's session (`gizai_agents::agents_md`); empty
    /// when it was told there is none, None when it wasn't told (the Chief, a session from before HT-88). Kept in the
    /// `told_memory` column after a line break (`told_column`), so it needs no migration.
    pub told_agents_md: Option<String>,
    /// HT-113: the fingerprint of the team rules a message last gave it (`team_rules`); empty when it was told there are none,
    /// None when it wasn't told (a session from before HT-113). Kept in the `told_memory` column too, on a line of its own
    /// after `TOLD_TEAM_RULES` (`told_column`), so it needs no migration.
    pub told_team_rules: Option<String>,
}

/// HT-113: what the line of the team rules' fingerprint starts with in `told_memory`'s column (`told_column`).
const TOLD_TEAM_RULES: &str = "team:";

/// HT-88: what `told_memory`'s column holds: the Memory's fingerprint, and the AGENTS.md's after a line break when there is
/// one. Neither has a line break (they are hex). HT-113: then the team rules' after a line break and `TOLD_TEAM_RULES`, when
/// there is one.
fn told_column(memory: Option<&str>, agents_md: Option<&str>, team_rules: Option<&str>) -> Option<String> {
    let mut column = match agents_md {
        Some(a) => Some(format!("{}\n{a}", memory.unwrap_or_default())),
        None => memory.map(String::from),
    };
    if let Some(t) = team_rules {
        column = Some(format!("{}\n{TOLD_TEAM_RULES}{t}", column.unwrap_or_default()));
    }
    column
}

/// HT-88: `told_column` read back: (told_memory, told_agents_md, told_team_rules).
fn split_told(column: Option<String>) -> (Option<String>, Option<String>, Option<String>) {
    let Some(c) = column else { return (None, None, None) };
    let mut parts = c.split('\n');
    let memory = parts.next().map(String::from);
    let (mut agents_md, mut team_rules) = (None, None);
    for p in parts {
        match p.strip_prefix(TOLD_TEAM_RULES) {
            Some(t) => team_rules = Some(t.to_string()),
            None if agents_md.is_none() => agents_md = Some(p.to_string()),
            None => {}
        }
    }
    (memory, agents_md, team_rules)
}

/// HT-11: after this long without an answer, the next message starts a new session (A11): 12 hours.
pub const RENEW_AFTER_MS: i64 = 12 * 60 * 60 * 1000;
/// HT-11: once an answer filled more than this share of the model's context (per cent), the next message starts a new
/// session (A11).
pub const RENEW_AT_PERCENT: i64 = 60;

/// HT-11: why the next message starts a new session instead of resuming it (A11), or None: it resumes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Renew {
    /// Its last answer ended more than `RENEW_AFTER_MS` before `now`.
    Quiet,
    /// Its last answer filled more than `RENEW_AT_PERCENT` of the model's context.
    Full,
}

impl SessionState {
    /// Whether a message at `now` renews the session (A11). A session without a recorded answer resumes.
    pub fn renew(&self, now: i64) -> Option<Renew> {
        if self.at.is_some_and(|at| now - at > RENEW_AFTER_MS) {
            return Some(Renew::Quiet);
        }
        match (self.context_tokens, self.window) {
            (Some(used), Some(room)) if room > 0 && used.saturating_mul(100) > room.saturating_mul(RENEW_AT_PERCENT) => Some(Renew::Full),
            _ => None,
        }
    }
}

/// HT-11: the chat's session state (`SessionState`); all None for a chat that isn't there.
pub fn session_state(db: &Db, thread_id: &str) -> Result<SessionState> {
    db.read(|c| Ok(c.query_row("SELECT session_at, session_context, session_window, told_day, told_memory FROM chat_threads WHERE id=?1", [thread_id],
                               |r| {
                                   let (told_memory, told_agents_md, told_team_rules) = split_told(r.get(4)?);
                                   Ok(SessionState { at: r.get(0)?, context_tokens: r.get(1)?, window: r.get(2)?, told_day: r.get(3)?, told_memory,
                                                     told_agents_md, told_team_rules })
                               })
        .optional()?.unwrap_or_default()))
}

/// HT-11: after an answer whose session started: its state as `state` has it, kept for the next message (`renew`, and what it
/// was told).
pub fn record_session_state(db: &Db, thread_id: &str, state: &SessionState) -> Result<()> {
    db.write(None, |w| {
        w.conn().execute("UPDATE chat_threads SET session_at=?2, session_context=?3, session_window=?4,
                          told_day=?5, told_memory=?6 WHERE id=?1",
                         rusqlite::params![thread_id, state.at, state.context_tokens, state.window, state.told_day,
                                           told_column(state.told_memory.as_deref(), state.told_agents_md.as_deref(),
                                                       state.told_team_rules.as_deref())])?;
        Ok(())
    })
}

/// What a chat says when Gizai stopped while an answer was being written (it crashed, or the computer went off).
pub const INTERRUPTED: &str = "Interrupted: Hersir closed before the Chief finished this answer.";

/// About how long (characters) the conversation a new session is handed may be.
pub const HANDOVER_CAP: usize = 40_000;
/// How much of a tool call's result the hand-over keeps.
const HANDOVER_RESULT: usize = 300;
/// How much of a tool call's input the hand-over keeps.
const HANDOVER_INPUT: usize = 200;

fn shorten(s: &str, n: usize) -> String {
    let flat = s.split_whitespace().collect::<Vec<_>>().join(" ");
    match flat.char_indices().nth(n) {
        Some((i, _)) => format!("{}…", &flat[..i]),
        None => flat,
    }
}

/// What a tool call was called on, from its input: `task: GA-12, comment: …` (its plain values, shortened).
fn tool_target(input: &Value) -> String {
    match input {
        Value::Object(map) => {
            let parts: Vec<String> = map.iter().filter_map(|(k, v)| match v {
                Value::String(s) if !s.trim().is_empty() => Some(format!("{k}: {s}")),
                Value::Number(n) => Some(format!("{k}: {n}")),
                Value::Bool(b) => Some(format!("{k}: {b}")),
                Value::Array(a) if !a.is_empty() => Some(format!("{k}: {}", Value::Array(a.clone()))),
                _ => None,
            }).collect();
            shorten(&parts.join(", "), HANDOVER_INPUT)
        }
        Value::Null => String::new(),
        other => shorten(&other.to_string(), HANDOVER_INPUT),
    }
}

/// What a note of Gizai's in a chat is about when it says what you decided on a call of the Chief's that waited for
/// you (GA-102): `meta.kind`.
pub const DECISION_NOTE: &str = "pending";

/// Whether `m` is a note of Gizai's that says what you decided on a call of the Chief's that waited for you.
pub fn is_decision_note(m: &ChatMessage) -> bool {
    m.role == "system" && m.meta.as_ref().and_then(|v| v.get("kind")).and_then(Value::as_str) == Some(DECISION_NOTE)
}

/// One message in the hand-over; None for Gizai's own notes, except those that say what you decided on a call that
/// waited for you.
fn handover_entry(m: &ChatMessage) -> Option<String> {
    let body = || m.body_md.clone().unwrap_or_default().trim().to_string();
    // HT-45: a Coordinator's answer in the main chat, and the tool calls of its blocks, are its own, not the Chief's
    let coordinator = crate::coordinator::answered_in_main(m.meta.as_ref()).map(|key| format!("{key}'s Coordinator"));
    match m.role.as_str() {
        // HT-47: Hersir's request for a board check or a look at a question in a Coordinator's thread
        "user" if crate::coordinator::is_hersirs_request(m.meta.as_ref()) => Some(format!("Hersir: {}", body())),
        "user" => Some(format!("User: {}", body())),
        // HT-7: something the Chief asked, perhaps in a board check, whose session isn't this chat's
        "agent" if m.item.is_some() => m.item.as_ref().map(|i| format!("You asked the user {}: {}", i.named(), body())),
        "agent" => Some(format!("{}: {}", coordinator.as_deref().unwrap_or("You"), body())),
        "system" if is_decision_note(m) => Some(format!("(Hersir: {})", body())),
        "tool" => {
            let name = m.tool_name.clone().unwrap_or_default();
            let name = own_tool(&name).unwrap_or(&name);
            let tool = m.tool.clone().unwrap_or(Value::Null);
            let target = tool_target(tool.get("input").unwrap_or(&Value::Null));
            let on = if target.is_empty() { String::new() } else { format!(" ({target})") };
            let result = match tool.get("result") {
                Some(Value::String(r)) if tool.get("isError").and_then(Value::as_bool) == Some(true) => format!("it failed: {}", shorten(r, HANDOVER_RESULT)),
                Some(Value::String(r)) => format!("its result began: {}", shorten(r, HANDOVER_RESULT)),
                Some(other) => format!("its result began: {}", shorten(&other.to_string(), HANDOVER_RESULT)),
                None => "it had no result".into(),
            };
            Some(format!("({} called {name}{on}; {result})", coordinator.as_deref().unwrap_or("You")))
        }
        _ => None,
    }
}

/// The conversation so far, for a new session that can't resume the chat's old one (the chat moved to another coding
/// CLI, whose account doesn't have it, or the session is gone): your messages and the Chief's, oldest first, and per
/// tool call its name, what it was called on (the card, doc or file) and the start of its result, so the new session
/// knows what was looked up and can look it up again. Gizai's own notes are left out, except those that say what you
/// decided on a call of the Chief's that waited for you (`is_decision_note`). When it is longer than `cap`
/// characters, the oldest messages go first and the first line says how many went.
pub fn handover(messages: &[ChatMessage], cap: usize) -> String {
    let entries: Vec<String> = messages.iter().filter_map(handover_entry).map(|e| shorten_keep_lines(&e, cap)).collect();
    let mut size = 0;
    let mut keep = 0;
    for e in entries.iter().rev() {
        let n = e.chars().count() + 2;
        if size + n > cap {
            break;
        }
        size += n;
        keep += 1;
    }
    let dropped = entries.len() - keep;
    let mut out = String::new();
    if dropped > 0 {
        out.push_str(&format!("(The {dropped} oldest {} left out, to keep this short.)\n\n", if dropped == 1 { "message is" } else { "messages are" }));
    }
    out.push_str(&entries[dropped..].join("\n\n"));
    out
}

/// At most `n` characters, keeping the text's lines (a message's own layout).
fn shorten_keep_lines(s: &str, n: usize) -> String {
    match s.char_indices().nth(n.saturating_sub(1)) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s.to_string(),
    }
}

/// The text a turn sends for messages that go together (the queue): one as it is; several oldest first, with a line
/// that says they were written while the Chief answered.
pub fn joined(texts: &[String]) -> String {
    match texts {
        [one] => one.clone(),
        many => format!("({} messages, written while you answered, oldest first:)\n\n{}", many.len(), many.join("\n\n")),
    }
}

/// A message you sent while the Chief was answering: it waits in the chat's queue until the answer is done.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueuedMessage {
    pub id: String,
    pub thread_id: String,
    pub body_md: String,
    pub created_at: i64,
    pub updated_at: i64,
    /// It waits for Send now (the answer before it was stopped or failed, or Gizai restarted); otherwise it goes by
    /// itself when the answer that is being written is done.
    pub held: bool,
    /// The files added to it; they go with it.
    pub files: Vec<FileRow>,
    /// GA-351: its details, which it keeps when it goes (`ChatMessage::meta`): `{from: "claude-desktop"}` for a message from
    /// Claude Desktop (`desktop_meta`); None for one you typed.
    pub meta: Option<Value>,
}

const QUEUE_SELECT: &str = "SELECT id, thread_id, body_md, created_at, updated_at, held_at, meta_json FROM chat_queue";

fn queued_row(r: &rusqlite::Row) -> rusqlite::Result<QueuedMessage> {
    let meta: Option<String> = r.get(6)?;
    Ok(QueuedMessage { id: r.get(0)?, thread_id: r.get(1)?, body_md: r.get(2)?, created_at: r.get(3)?, updated_at: r.get(4)?,
                       held: r.get::<_, Option<i64>>(5)?.is_some(), files: vec![], meta: meta.and_then(|t| serde_json::from_str(&t).ok()) })
}

/// A queued message with its files.
fn get_queued(c: &rusqlite::Connection, id: &str) -> Result<QueuedMessage> {
    let mut q = c.query_row(&format!("{QUEUE_SELECT} WHERE id=?1"), [id], queued_row)?;
    q.files = files::of_owner(c, FILE_OWNER, id)?;
    Ok(q)
}

fn queue_in(c: &rusqlite::Connection, thread_id: &str) -> Result<Vec<QueuedMessage>> {
    // HT-63: by when they were written, so a message put back in the queue (`requeue`) takes its place among them
    let mut st = c.prepare(&format!("{QUEUE_SELECT} WHERE thread_id=?1 ORDER BY created_at, rowid"))?;
    let mut items = st.query_map([thread_id], queued_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
    for q in &mut items {
        q.files = files::of_owner(c, FILE_OWNER, &q.id)?;
    }
    Ok(items)
}

/// The chat's queued messages, in the order they were written.
pub fn queue(db: &Db, thread_id: &str) -> Result<Vec<QueuedMessage>> {
    db.read(|c| queue_in(c, thread_id))
}

/// A message's text, trimmed; it may be empty only when the message carries files.
fn queue_text(text: &str, has_files: bool) -> Result<String> {
    let text = text.trim();
    if text.is_empty() && !has_files {
        return Err(Error::Invalid("type a message first".into()));
    }
    Ok(text.to_string())
}

/// Queues a message while the Chief answers: it goes when the answer is done.
pub fn enqueue(db: &Db, you: &str, thread_id: &str, text: &str) -> Result<QueuedMessage> {
    enqueue_with_files(db, you, thread_id, text, &[])
}

/// `enqueue` for a message that carries files (stored already, `files::store`): they wait with it and go with it.
pub fn enqueue_with_files(db: &Db, you: &str, thread_id: &str, text: &str, blobs: &[Blob]) -> Result<QueuedMessage> {
    enqueue_with_meta(db, you, thread_id, text, blobs, None)
}

/// GA-351: `enqueue_with_files` for a message with details (`meta`, like `desktop_meta` for one from Claude Desktop), which it
/// keeps while it waits, after an edit too, and when it goes (`send_queued`). HT-7: one that answers an item (`answer_meta`)
/// marks it answered as it is queued, as `add_message` does.
pub fn enqueue_with_meta(db: &Db, you: &str, thread_id: &str, text: &str, blobs: &[Blob], meta: Option<&Value>) -> Result<QueuedMessage> {
    let text = queue_text(text, !blobs.is_empty())?;
    db.write(Some(you), |w| {
        let c = w.conn();
        get_thread_in(c, thread_id)?;
        mark_answered(w, thread_id, meta)?;
        let (id, now) = (ids::new_id(), ids::now_ms());
        c.execute("INSERT INTO chat_queue(id, created_at, updated_at, thread_id, author_actor_id, body_md, meta_json) VALUES (?1, ?2, ?2, ?3, ?4, ?5, ?6)",
                  rusqlite::params![id, now, thread_id, you, text, meta.map(Value::to_string)])?;
        w.insert("chat_queue", &id, serde_json::json!({"thread": thread_id}))?;
        // Under the id the message keeps when it goes (`send_queued`), so they need no change then.
        for b in blobs {
            files::insert(w, Some(you), FILE_OWNER, &id, b)?;
        }
        get_queued(w.conn(), &id)
    })
}

fn get_thread_in(c: &rusqlite::Connection, id: &str) -> Result<()> {
    c.query_row("SELECT 1 FROM chat_threads WHERE id=?1 AND deleted_at IS NULL", [id], |_| Ok(())).optional()?
        .ok_or_else(|| Error::NotFound(format!("chat {id}")))
}

/// Changes a queued message's text, until it goes. Its files stay; with files, the text may be empty.
pub fn edit_queued(db: &Db, you: &str, id: &str, text: &str) -> Result<QueuedMessage> {
    let has_files = !db.read(|c| files::of_owner(c, FILE_OWNER, id))?.is_empty();
    let text = queue_text(text, has_files)?;
    db.write(Some(you), |w| {
        let c = w.conn();
        let n = c.execute("UPDATE chat_queue SET body_md=?2, updated_at=?3 WHERE id=?1", rusqlite::params![id, text, ids::now_ms()])?;
        if n == 0 {
            return Err(Error::Invalid("that message has gone already, so it can't be changed".into()));
        }
        w.update("chat_queue", id, serde_json::json!({"edited": true}))?;
        get_queued(c, id)
    })
}

/// Removes a queued message, with its files, until it goes. HT-7: the item it answered has no answer then, so it waits again.
pub fn remove_queued(db: &Db, you: &str, id: &str) -> Result<()> {
    db.write(Some(you), |w| {
        let meta = w.conn().query_row(&format!("{QUEUE_SELECT} WHERE id=?1"), [id], queued_row).optional()?.and_then(|q| q.meta);
        let n = w.conn().execute("DELETE FROM chat_queue WHERE id=?1", [id])?;
        if n == 0 {
            return Err(Error::Invalid("that message has gone already".into()));
        }
        w.delete("chat_queue", id)?;
        if let Some(item) = answers(meta.as_ref()) {
            w.conn().execute("UPDATE chat_messages SET answered_at=NULL WHERE id=?1 AND kind IS NOT NULL", [item])?;
            w.update("chat_messages", item, serde_json::json!({"answered": false}))?;
        }
        let now = ids::now_ms();
        for f in files::of_owner(w.conn(), FILE_OWNER, id)? {
            w.conn().execute("UPDATE files SET deleted_at=?2, updated_at=?2, updated_by=?3, version=version+1 WHERE id=?1 AND deleted_at IS NULL",
                             rusqlite::params![f.id, now, you])?;
            w.delete("files", &f.id)?;
        }
        Ok(())
    })
}

/// The answer was stopped or failed: the chat's queued messages wait for Send now instead of going by themselves.
pub fn hold_queue(db: &Db, thread_id: &str) -> Result<usize> {
    db.write(None, |w| Ok(w.conn().execute("UPDATE chat_queue SET held_at=?2 WHERE thread_id=?1 AND held_at IS NULL",
                                            rusqlite::params![thread_id, ids::now_ms()])?))
}

/// At start-up: queued messages wait for Send now, as after a failed answer (the answer they waited for is gone).
pub fn hold_all_queues(db: &Db) -> Result<usize> {
    db.write(None, |w| Ok(w.conn().execute("UPDATE chat_queue SET held_at=?1 WHERE held_at IS NULL", [ids::now_ms()])?))
}

/// Send now while an answer is being written: the chat's waiting messages go when that answer is done.
pub fn release_queue(db: &Db, thread_id: &str) -> Result<usize> {
    db.write(None, |w| Ok(w.conn().execute("UPDATE chat_queue SET held_at=NULL WHERE thread_id=?1 AND held_at IS NOT NULL", [thread_id])?))
}

/// HT-63: your messages `ids` in the chat `thread_id` that went into an answer while it was written, and that its CLI didn't
/// take in before the answer was stopped or failed (or the Chief couldn't answer the next one): each leaves the chat and waits
/// in its queue again, under its own id, so its files and details (`meta`) stay with it, with the time it was written. It goes
/// as any queued message does; the caller holds it for Send now (`hold_queue`). What it answered stays answered, as it was
/// when it was sent. A message that isn't a user's in this chat is left as it is. Returns the ids moved.
pub fn requeue(db: &Db, thread_id: &str, ids: &[String]) -> Result<Vec<String>> {
    if ids.is_empty() {
        return Ok(vec![]);
    }
    db.write(None, |w| {
        let now = ids::now_ms();
        let mut moved = vec![];
        for id in ids {
            let n = w.conn().execute(
                "INSERT INTO chat_queue(id, created_at, updated_at, thread_id, author_actor_id, body_md, meta_json)
                 SELECT id, created_at, ?3, thread_id, author_actor_id, COALESCE(body_md, ''), meta_json FROM chat_messages
                 WHERE id=?1 AND thread_id=?2 AND role='user' AND deleted_at IS NULL",
                rusqlite::params![id, thread_id, now])?;
            if n == 0 {
                continue;
            }
            w.conn().execute("DELETE FROM chat_messages WHERE id=?1", [id])?;
            w.delete("chat_messages", id)?;
            w.insert("chat_queue", id, serde_json::json!({"thread": thread_id, "requeued": true}))?;
            moved.push(id.clone());
        }
        Ok(moved)
    })
}

/// Whether the chat has queued messages that go by themselves when the answer is done.
pub fn queue_ready(db: &Db, thread_id: &str) -> Result<bool> {
    db.read(|c| Ok(c.query_row("SELECT count(*) FROM chat_queue WHERE thread_id=?1 AND held_at IS NULL", [thread_id], |r| r.get::<_, i64>(0))? > 0))
}

/// The queued messages go: they leave the queue and become your messages in the chat, each its own, in the order they
/// were written, in one write. Each keeps its id, and so its files, and its details (GA-351: a message from Claude Desktop
/// stays marked so). `all`: the waiting ones too (Send now), else only those that go by themselves. Returns them as saved;
/// none when nothing was queued.
pub fn send_queued(db: &Db, thread_id: &str, all: bool) -> Result<Vec<ChatMessage>> {
    db.write(None, |w| {
        let items: Vec<(QueuedMessage, Option<String>)> = {
            let c = w.conn();
            let mut st = c.prepare(&format!(
                "SELECT id, thread_id, body_md, created_at, updated_at, held_at, meta_json, author_actor_id FROM chat_queue WHERE thread_id=?1 {} ORDER BY created_at, rowid",
                if all { "" } else { "AND held_at IS NULL" }))?;
            st.query_map([thread_id], |r| Ok((queued_row(r)?, r.get(7)?)))?.collect::<rusqlite::Result<Vec<_>>>()?
        };
        let mut out = vec![];
        for (q, author) in items {
            w.conn().execute("DELETE FROM chat_queue WHERE id=?1", [&q.id])?;
            w.delete("chat_queue", &q.id)?;
            let id = insert_message(w, &NewMessage { thread_id: thread_id.into(), role: "user".into(), author_id: author, body_md: Some(q.body_md),
                                                     id: Some(q.id), meta: q.meta, ..Default::default() })?;
            out.push(get_message(w.conn(), &id)?);
        }
        Ok(out)
    })
}
