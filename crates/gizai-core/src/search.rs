//! HT-27: search over every message, and over cards, pull requests and files (`search`). The chat's search panel asks it at
//! each key: hits in groups (messages, cards, pull requests, files), each with a snippet and the ranges in it that match, and
//! how many hits each group has, for its chips.
//!
//! - Messages: yours and the Chief's, in the main chat and in earlier chats (each hit says which), found through the full-text
//!   index `chat_search` (migration 0030), which triggers keep as messages are written, edited and deleted. So a word from a
//!   message months back is found without reading the chat. Tool calls and Hersir's notes stay out.
//! - Cards: their identifier, title and description; pull requests: a card's pull request by its card's identifier and title
//!   and its number. Both through a second index, `task_search` (also migration 0030), kept the same way.
//! - Files: the files added to messages, cards and their comments, by name. Names are short, so they are read with a rough
//!   filter in SQL and checked here.
//!
//! What matches: every word of the query, in any order, each as the start of a word in the text (`webh` finds "webhook").
//! Words joined by a sign are found together (`API-41` finds "API-41", not "API" and "41" apart), and so is a phrase in
//! double quotes, there without the start-of-a-word rule, and a lone word of one character, which only finds itself. Case
//! and accents don't count (`cafe` finds "Café"), as in the index. A query without letters or digits finds nothing.
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;

use crate::db::Db;
use crate::{Error, Result};

/// Where a search looks: everywhere, or in one group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    All,
    Messages,
    Cards,
    PullRequests,
    Files,
}

/// The scopes by name, as `search` takes them.
pub const SCOPES: [&str; 5] = ["all", "messages", "cards", "pull_requests", "files"];

impl Scope {
    /// The scope `name` names (`SCOPES`); empty is `all`. Any other is refused.
    pub fn parse(name: &str) -> Result<Scope> {
        Ok(match name.trim() {
            "" | "all" => Scope::All,
            "messages" => Scope::Messages,
            "cards" => Scope::Cards,
            "pull_requests" => Scope::PullRequests,
            "files" => Scope::Files,
            other => return Err(Error::Invalid(format!("Search looks in all, messages, cards, pull_requests or files, not {other}."))),
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Scope::All => "all",
            Scope::Messages => "messages",
            Scope::Cards => "cards",
            Scope::PullRequests => "pull_requests",
            Scope::Files => "files",
        }
    }

    /// Whether a search in this scope shows the hits of `group`.
    fn shows(self, group: Scope) -> bool {
        self == Scope::All || self == group
    }
}

/// How many hits a group holds at most when no limit is asked for, and at most.
pub const LIMIT: usize = 20;
pub const LIMIT_MAX: usize = 200;
/// How long a snippet is at most, in characters, without the "…" at a cut end.
pub const SNIPPET_MAX: usize = 160;
/// How much of the line before the first match a snippet of a long line keeps, in characters.
const SNIPPET_LEAD: usize = 40;

/// What a search found (`search`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Results {
    /// The query as it was asked.
    pub query: String,
    /// The scope it looked in (`SCOPES`).
    pub scope: &'static str,
    /// The project it was narrowed to; None: all projects.
    pub project_id: Option<String>,
    /// The groups in the scope that have hits, in this order: messages, cards, pull requests, files.
    pub groups: Vec<Group>,
    /// How many hits each group has, also those outside the scope (the chips' counts).
    pub counts: Counts,
    /// How many messages the search looked through: all of yours and the Chief's in chats that weren't deleted, also those
    /// the chat hasn't loaded.
    pub messages_searched: i64,
}

/// How many hits each group has.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    pub messages: usize,
    pub cards: usize,
    pub pull_requests: usize,
    pub files: usize,
}

/// One group of hits.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    /// messages | cards | pull_requests | files
    pub scope: &'static str,
    /// All its hits, also those past the limit.
    pub total: usize,
    /// Its first hits, at most the limit: messages newest first; cards with the match in their identifier or title first,
    /// then by their last change; pull requests by their card's last change; files newest first.
    pub hits: Vec<Hit>,
}

/// One hit. Each has a `snippet`, one line of plain text (Markdown taken out, at most `SNIPPET_MAX` characters and a "…" at
/// an end it cut), and `ranges`, where the query's words are in it: `[start, end]` pairs in UTF-16 code units, the way
/// JavaScript counts (`snippet.slice(start, end)`), in order and apart. No ranges: the match is elsewhere (a card's identifier,
/// a link's target).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum Hit {
    /// A message of yours (`role` user) or the Chief's (agent). `earlier`: it is in an earlier chat, not the main chat. The
    /// snippet is the first line of its text that matches. Open it with `chat::messages_around`.
    Message {
        id: String,
        thread_id: String,
        thread_title: String,
        earlier: bool,
        role: String,
        author_name: Option<String>,
        created_at: i64,
        snippet: String,
        ranges: Vec<[usize; 2]>,
    },
    /// A card, with its column. The snippet is its title when the title matches, else the line of its description that does.
    Card {
        id: String,
        identifier: String,
        title: String,
        column: String,
        category: String,
        project_id: Option<String>,
        updated_at: i64,
        snippet: String,
        ranges: Vec<[usize; 2]>,
    },
    /// A card's pull request: its number (from its link), state (open, draft, merged, closed, or None before Hersir checked)
    /// and the card's branch. The snippet is the card's title.
    PullRequest {
        task_id: String,
        identifier: String,
        title: String,
        number: Option<i64>,
        state: Option<String>,
        url: String,
        branch: Option<String>,
        project_id: Option<String>,
        updated_at: i64,
        snippet: String,
        ranges: Vec<[usize; 2]>,
    },
    /// A file added to a message (`message_id`, `thread_id`, `earlier`), or to a card or one of its comments (`task_id`,
    /// `identifier`). The snippet is its name.
    File {
        id: String,
        name: String,
        mime: Option<String>,
        size_bytes: i64,
        created_at: i64,
        owner_type: String,
        message_id: Option<String>,
        thread_id: Option<String>,
        earlier: bool,
        task_id: Option<String>,
        identifier: Option<String>,
        snippet: String,
        ranges: Vec<[usize; 2]>,
    },
}

/// Searches for `query` in `scope` (`SCOPES`; empty: all), narrowed to the project `project_id` when given: its cards, their
/// pull requests and files, and the messages that link the project or one of its cards. At most `limit` hits per group (20
/// when None, at most 200, at least 1). An unknown scope or project is refused. A query without letters or digits finds
/// nothing.
pub fn search(db: &Db, query: &str, scope: &str, project_id: Option<&str>, limit: Option<usize>) -> Result<Results> {
    let scope = Scope::parse(scope)?;
    let limit = limit.unwrap_or(LIMIT).clamp(1, LIMIT_MAX);
    let q = Query::parse(query);
    let project_id = project_id.map(str::trim).filter(|p| !p.is_empty());
    db.read(|c| {
        let project = project_id.map(|id| project(c, id)).transpose()?;
        let mut found = Results {
            query: query.to_string(),
            scope: scope.name(),
            project_id: project.as_ref().map(|p| p.id.clone()),
            groups: vec![],
            counts: Counts::default(),
            messages_searched: messages_searched(c)?,
        };
        if q.is_empty() {
            return Ok(found);
        }
        let room = |group: Scope| if scope.shows(group) { limit } else { 0 };
        let groups = [
            (Scope::Messages, messages(c, &q, project.as_ref(), room(Scope::Messages))?),
            (Scope::Cards, cards(c, &q, project.as_ref(), room(Scope::Cards))?),
            (Scope::PullRequests, pull_requests(c, &q, project.as_ref(), room(Scope::PullRequests))?),
            (Scope::Files, files(c, &q, project.as_ref(), room(Scope::Files))?),
        ];
        for (group, (total, hits)) in groups {
            match group {
                Scope::Messages => found.counts.messages = total,
                Scope::Cards => found.counts.cards = total,
                Scope::PullRequests => found.counts.pull_requests = total,
                _ => found.counts.files = total,
            }
            if scope.shows(group) && total > 0 {
                found.groups.push(Group { scope: group.name(), total, hits });
            }
        }
        Ok(found)
    })
}

/// The project a search is narrowed to.
struct Project {
    id: String,
    /// Its key in upper case, which its cards' identifiers start with.
    key: String,
}

fn project(c: &Connection, id: &str) -> Result<Project> {
    c.query_row("SELECT id, upper(key) FROM projects WHERE id = ?1 AND deleted_at IS NULL", [id], |r| Ok(Project { id: r.get(0)?, key: r.get(1)? }))
        .optional()?.ok_or_else(|| Error::NotFound(format!("project {id}")))
}

/// How many messages are in the index, in chats that weren't deleted: those in the index (its count reads none of the
/// messages, so a chat's tool calls cost nothing), less those of deleted chats and of the Coordinators' own threads (HT-44).
fn messages_searched(c: &Connection) -> Result<i64> {
    let indexed: i64 = c.query_row("SELECT count(*) FROM chat_search", [], |r| r.get(0))?;
    let in_deleted: i64 = c.query_row(
        "SELECT count(*) FROM chat_threads t JOIN chat_messages m ON m.thread_id = t.id
          WHERE (t.deleted_at IS NOT NULL OR t.coordinator_of IS NOT NULL) AND m.role IN ('user', 'agent') AND m.deleted_at IS NULL AND m.body_md IS NOT NULL",
        [], |r| r.get(0))?;
    Ok((indexed - in_deleted).max(0))
}

/// SQL: the message `m` belongs to the project `?3` (key `?4`, upper case), or no project is asked for (`?3` NULL): it links
/// the project or one of its cards (`[Hersir](hersir:project/GA)`, `[GA-12](hersir:task/GA-12)`, also by their older scheme
/// `gizai:`), or it is an item about one of its cards.
const IN_PROJECT: &str = "(?3 IS NULL
    OR instr(upper(m.body_md), ':PROJECT/' || ?4 || ')') > 0 OR instr(upper(m.body_md), ':PROJECT/' || upper(?3) || ')') > 0
    OR instr(upper(m.body_md), ':TASK/' || ?4 || '-') > 0
    OR EXISTS (SELECT 1 FROM json_each(m.task_ids_json) j JOIN tasks pt ON pt.id = j.value WHERE pt.project_id = ?3))";

/// The messages that match: how many, and the newest `limit`.
fn messages(c: &Connection, q: &Query, project: Option<&Project>, limit: usize) -> Result<(usize, Vec<Hit>)> {
    let fts = q.fts();
    let (pid, key) = (project.map(|p| p.id.as_str()), project.map(|p| p.key.as_str()));
    // HT-44: never a Coordinator's own thread
    let from = "FROM chat_search s JOIN chat_messages m ON m.rowid = s.rowid
                JOIN chat_threads t ON t.id = m.thread_id AND t.deleted_at IS NULL AND t.coordinator_of IS NULL";
    let total: i64 = c.prepare_cached(&format!("SELECT count(*) {from} WHERE chat_search MATCH ?1 AND m.deleted_at IS NULL AND {IN_PROJECT}"))?
        .query_row(rusqlite::params![fts, 0, pid, key], |r| r.get(0))?;
    if limit == 0 || total == 0 {
        return Ok((total as usize, vec![]));
    }
    let main = crate::chat::main_thread_in(c)?;
    let mut st = c.prepare_cached(&format!(
        "SELECT m.id, m.thread_id, COALESCE(t.title, 'New chat'), m.role, a.name, m.body_md, m.created_at {from}
           LEFT JOIN actors a ON a.id = m.author_actor_id
          WHERE chat_search MATCH ?1 AND m.deleted_at IS NULL AND {IN_PROJECT}
          ORDER BY s.rowid DESC LIMIT ?2"))?;
    let rows = st.query_map(rusqlite::params![fts, limit as i64, pid, key], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, Option<String>>(4)?,
            r.get::<_, Option<String>>(5)?, r.get::<_, i64>(6)?))
    })?.collect::<rusqlite::Result<Vec<_>>>()?;
    // HT-11: the message rows read count as the chat's reads do (`Db::message_rows_read`)
    crate::db::count_message_rows(rows.len() as u64);
    let hits = rows.into_iter().map(|(id, thread_id, thread_title, role, author_name, body, created_at)| {
        let (snippet, ranges) = snippet(q, &plain(body.as_deref().unwrap_or_default()));
        let earlier = main.as_deref() != Some(thread_id.as_str());
        Hit::Message { id, thread_id, thread_title, earlier, role, author_name, created_at, snippet, ranges }
    }).collect();
    Ok((total as usize, hits))
}

/// SQL: `hay` holds each word of `?2` (`Query::rough`) somewhere: a rough filter for the files, which `Query::matches`
/// checks after.
fn holds_words(hay: &str) -> String {
    format!("NOT EXISTS (SELECT 1 FROM json_each(?2) w WHERE ({hay}) NOT LIKE '%' || w.value || '%')")
}

/// The cards (`task_search`, migration 0030) that match: how many, and the first `limit`, those whose identifier or title
/// match first (bm25, the identifier and title weighing most), then by their last change. Archived cards are out of the index.
fn cards(c: &Connection, q: &Query, project: Option<&Project>, limit: usize) -> Result<(usize, Vec<Hit>)> {
    let fts = format!("{{identifier title body}} : ({})", q.fts());
    let pid = project.map(|p| p.id.as_str());
    let from = "FROM task_search s JOIN tasks t ON t.rowid = s.rowid";
    let filter = "task_search MATCH ?1 AND t.deleted_at IS NULL AND (?2 IS NULL OR t.project_id = ?2)";
    let total: i64 = c.prepare_cached(&format!("SELECT count(*) {from} WHERE {filter}"))?.query_row(rusqlite::params![fts, pid], |r| r.get(0))?;
    if limit == 0 || total == 0 {
        return Ok((total as usize, vec![]));
    }
    let mut st = c.prepare_cached(&format!(
        "SELECT t.id, t.identifier, t.title, t.description_md, COALESCE(ws.name, ''), COALESCE(ws.category, t.state_category), t.project_id, t.updated_at
           {from} LEFT JOIN workflow_states ws ON ws.id = t.state_id
          WHERE {filter}
          ORDER BY bm25(task_search, 10.0, 5.0, 1.0, 0.0), t.updated_at DESC, t.rowid DESC LIMIT ?3"))?;
    let rows = st.query_map(rusqlite::params![fts, pid, limit as i64], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?,
            r.get::<_, String>(5)?, r.get::<_, Option<String>>(6)?, r.get::<_, i64>(7)?))
    })?.collect::<rusqlite::Result<Vec<_>>>()?;
    let hits = rows.into_iter().map(|(id, identifier, title, description, column, category, project_id, updated_at)| {
        // the title when it holds a word of the query, else the line of the description that does, else the title
        let description = plain(&description);
        let (snippet, ranges) = if q.first_at(&title).is_none() && q.first_at(&description).is_some() { snippet(q, &description) } else { snippet(q, &title) };
        Hit::Card { id, identifier, title, column, category, project_id, updated_at, snippet, ranges }
    }).collect();
    Ok((total as usize, hits))
}

/// A pull request's number, from its link: the digits at its end (`…/pull/212`, `…/pull-requests/7/`), as the index has it.
fn pr_number(url: &str) -> Option<i64> {
    let url = url.trim_end_matches('/');
    url[url.trim_end_matches(|ch: char| ch.is_ascii_digit()).len()..].parse().ok()
}

/// The cards' pull requests (`task_search`) that match by their card's identifier or title or their number: how many, and
/// the first `limit` by their card's last change.
fn pull_requests(c: &Connection, q: &Query, project: Option<&Project>, limit: usize) -> Result<(usize, Vec<Hit>)> {
    let fts = format!("{{identifier title pr}} : ({})", q.fts());
    let pid = project.map(|p| p.id.as_str());
    let from = "FROM task_search s JOIN tasks t ON t.rowid = s.rowid";
    let filter = "task_search MATCH ?1 AND t.deleted_at IS NULL AND t.pr_url IS NOT NULL AND trim(t.pr_url) <> '' AND (?2 IS NULL OR t.project_id = ?2)";
    let total: i64 = c.prepare_cached(&format!("SELECT count(*) {from} WHERE {filter}"))?.query_row(rusqlite::params![fts, pid], |r| r.get(0))?;
    if limit == 0 || total == 0 {
        return Ok((total as usize, vec![]));
    }
    let mut st = c.prepare_cached(&format!(
        "SELECT t.id, t.identifier, t.title, t.pr_url, t.pr_state, t.branch, t.project_id, t.updated_at {from}
          WHERE {filter} ORDER BY t.updated_at DESC, t.rowid DESC LIMIT ?3"))?;
    let rows = st.query_map(rusqlite::params![fts, pid, limit as i64], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, Option<String>>(4)?,
            r.get::<_, Option<String>>(5)?, r.get::<_, Option<String>>(6)?, r.get::<_, i64>(7)?))
    })?.collect::<rusqlite::Result<Vec<_>>>()?;
    let hits = rows.into_iter().map(|(task_id, identifier, title, url, state, branch, project_id, updated_at)| {
        let (snippet, ranges) = snippet(q, &title);
        Hit::PullRequest { task_id, identifier, title, number: pr_number(&url), state, url, branch, project_id, updated_at, snippet, ranges }
    }).collect();
    Ok((total as usize, hits))
}

/// The files that match by name: how many, and the newest `limit`. Those of messages (sent, in chats that weren't deleted),
/// of cards and of their comments; with a project, those of its cards and of the messages that belong to it (`IN_PROJECT`).
fn files(c: &Connection, q: &Query, project: Option<&Project>, limit: usize) -> Result<(usize, Vec<Hit>)> {
    let mut st = c.prepare_cached(&format!(
        "SELECT f.id, f.name, f.mime, f.size_bytes, f.created_at, f.owner_type, f.owner_id, th.id, tk.id, tk.identifier
           FROM files f
           LEFT JOIN chat_messages m ON f.owner_type = 'chat_message' AND m.id = f.owner_id AND m.deleted_at IS NULL
           LEFT JOIN chat_threads th ON th.id = m.thread_id AND th.deleted_at IS NULL AND th.coordinator_of IS NULL
           LEFT JOIN comments cm ON f.owner_type = 'comment' AND cm.id = f.owner_id AND cm.deleted_at IS NULL
           LEFT JOIN tasks tk ON tk.id = (CASE f.owner_type WHEN 'task' THEN f.owner_id WHEN 'comment' THEN cm.task_id END) AND tk.deleted_at IS NULL
          WHERE f.deleted_at IS NULL AND f.owner_type IN ('chat_message', 'task', 'comment') AND (th.id IS NOT NULL OR tk.id IS NOT NULL)
            AND {}
            AND (?3 IS NULL OR tk.project_id = ?3 OR (th.id IS NOT NULL AND {IN_PROJECT}))
          ORDER BY f.created_at DESC, f.rowid DESC", holds_words("f.name")))?;
    let rows = st.query_map(rusqlite::params![0, q.rough(), project.map(|p| &p.id), project.map(|p| &p.key)], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, i64>(3)?, r.get::<_, i64>(4)?,
            r.get::<_, String>(5)?, r.get::<_, String>(6)?, r.get::<_, Option<String>>(7)?, r.get::<_, Option<String>>(8)?,
            r.get::<_, Option<String>>(9)?))
    })?.collect::<rusqlite::Result<Vec<_>>>()?;
    let main = if rows.iter().any(|r| r.7.is_some()) { crate::chat::main_thread_in(c)? } else { None };
    let found: Vec<Hit> = rows.into_iter().filter_map(|(id, name, mime, size_bytes, created_at, owner_type, owner_id, thread_id, task_id, identifier)| {
        if !q.matches(&name) {
            return None;
        }
        let (snippet, ranges) = snippet(q, &name);
        let message_id = (owner_type == "chat_message").then_some(owner_id);
        let earlier = thread_id.as_deref().is_some_and(|t| main.as_deref() != Some(t));
        Some(Hit::File { id, name, mime, size_bytes, created_at, owner_type, message_id, thread_id, earlier, task_id, identifier, snippet, ranges })
    }).collect();
    let total = found.len();
    Ok((total, found.into_iter().take(limit).collect()))
}

// ---- The query, and where it matches ----------------------------------------------------------------------------------

/// A search query: its phrases, which a text must all hold.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query {
    phrases: Vec<Phrase>,
}

/// Words that must follow each other in a text: a word of the query (`API-41` is "api" then "41") or a phrase in quotes.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Phrase {
    /// Folded (`fold`).
    words: Vec<String>,
    /// The last word may be the start of a longer one: not in quotes, and not a lone word of one character.
    prefix: bool,
}

impl Query {
    /// The query in `text`: each part between spaces is a phrase of its words, and so is each part in double quotes.
    pub fn parse(text: &str) -> Query {
        let mut phrases = vec![];
        let mut rest = text;
        loop {
            rest = rest.trim_start();
            if rest.is_empty() {
                break;
            }
            let (part, quoted, next) = match rest.strip_prefix('"') {
                Some(inner) => match inner.find('"') {
                    Some(end) => (&inner[..end], true, &inner[end + 1..]),
                    None => (inner, true, ""),
                },
                None => {
                    let end = rest.find(|ch: char| ch.is_whitespace() || ch == '"').unwrap_or(rest.len());
                    (&rest[..end], false, &rest[end..])
                }
            };
            let toks: Vec<Token> = tokens(part).into_iter().filter(|t| !t.folded.is_empty()).collect();
            if !toks.is_empty() {
                let words: Vec<String> = toks.into_iter().map(|t| t.folded).collect();
                let prefix = !quoted && !(words.len() == 1 && words[0].chars().count() < 2);
                phrases.push(Phrase { words, prefix });
            }
            rest = next;
        }
        Query { phrases }
    }

    /// Nothing to search for: the query has no letters or digits.
    pub fn is_empty(&self) -> bool {
        self.phrases.is_empty()
    }

    /// The query for the index (FTS5): each phrase in quotes, `*` after one whose last word may be the start of a longer one.
    pub fn fts(&self) -> String {
        self.phrases.iter().map(|p| format!("\"{}\"{}", p.words.join(" "), if p.prefix { "*" } else { "" })).collect::<Vec<_>>().join(" ")
    }

    /// For the rough filter in SQL (`holds_words`): each word of the query as a LIKE pattern that ignores accents (and case
    /// for A to Z): the letters that often carry one (`ROUGH`) match any one character, so "cafe" lets "Café" through.
    fn rough(&self) -> String {
        let words: Vec<String> = self.phrases.iter().flat_map(|p| &p.words)
            .map(|w| w.chars().map(|ch| if ROUGH.contains(ch) { '_' } else { ch }).collect()).collect();
        serde_json::to_string(&words).unwrap_or_else(|_| "[]".into())
    }

    /// Whether `text` holds every phrase.
    pub fn matches(&self, text: &str) -> bool {
        let toks = tokens(text);
        !self.is_empty() && self.phrases.iter().all(|p| p.places(&toks).next().is_some())
    }

    /// Where in `text` the phrases are (bytes), in order, those that touch or overlap joined.
    pub fn places(&self, text: &str) -> Vec<(usize, usize)> {
        let toks = tokens(text);
        let mut all: Vec<(usize, usize)> = self.phrases.iter().flat_map(|p| p.places(&toks).collect::<Vec<_>>()).collect();
        all.sort();
        let mut joined: Vec<(usize, usize)> = vec![];
        for (start, end) in all {
            match joined.last_mut() {
                Some(last) if start <= last.1 => last.1 = last.1.max(end),
                _ => joined.push((start, end)),
            }
        }
        joined
    }

    /// Where in `text` the first phrase found starts (a byte), if any is there.
    fn first_at(&self, text: &str) -> Option<usize> {
        self.places(text).first().map(|p| p.0)
    }
}

impl Phrase {
    /// Where the phrase is among the words `toks`: from the start of its first word to the end of its last.
    fn places<'a>(&'a self, toks: &'a [Token]) -> impl Iterator<Item = (usize, usize)> + 'a {
        let n = self.words.len();
        (0..toks.len().saturating_sub(n - 1)).filter_map(move |i| {
            let at = &toks[i..i + n];
            let found = at.iter().zip(&self.words).enumerate().all(|(k, (t, w))| {
                if k == n - 1 && self.prefix { t.folded.starts_with(w.as_str()) } else { t.folded == *w }
            });
            found.then(|| (at[0].start, at[n - 1].end))
        })
    }
}

/// The letters the rough filter in SQL lets stand for any one character (`Query::rough`): those that most often carry an
/// accent in the languages Hersir's people write.
const ROUGH: &str = "aceinouy";

/// A word in a text: where it is (bytes) and its folded form (`fold`).
#[derive(Debug, Clone)]
struct Token {
    start: usize,
    end: usize,
    folded: String,
}

/// Whether `ch` is part of a word, as for the index's tokenizer (unicode61): letters, digits and private use characters;
/// accents written apart (combining marks) too, which `fold` leaves out.
fn word_char(ch: char) -> bool {
    ch.is_alphanumeric() || combining(ch) || ('\u{E000}'..='\u{F8FF}').contains(&ch)
}

fn combining(ch: char) -> bool {
    ('\u{0300}'..='\u{036F}').contains(&ch)
}

/// The words of `text`.
fn tokens(text: &str) -> Vec<Token> {
    let mut out = vec![];
    let mut start = None;
    for (i, ch) in text.char_indices() {
        if word_char(ch) {
            start.get_or_insert(i);
        } else if let Some(s) = start.take() {
            out.push(Token { start: s, end: i, folded: fold(&text[s..i]) });
        }
    }
    if let Some(s) = start {
        out.push(Token { start: s, end: text.len(), folded: fold(&text[s..]) });
    }
    out
}

/// A word in lower case without its accents, as the index keeps it (unicode61 with remove_diacritics 2), for the Latin
/// letters: "Café" is "cafe", "ideeën" "ideeen".
fn fold(word: &str) -> String {
    let mut out = String::with_capacity(word.len());
    for ch in word.chars() {
        if combining(ch) {
            continue;
        }
        match base_letter(ch) {
            Some(b) => out.push(b),
            None => out.extend(ch.to_lowercase()),
        }
    }
    out
}

/// A Latin letter with an accent as its letter without one, in lower case.
fn base_letter(ch: char) -> Option<char> {
    Some(match ch {
        'À'..='Å' | 'à'..='å' | 'Ā'..='ą' => 'a',
        'Ç' | 'ç' | 'Ć'..='č' => 'c',
        'Ď'..='đ' => 'd',
        'È'..='Ë' | 'è'..='ë' | 'Ē'..='ě' => 'e',
        'Ĝ'..='ģ' => 'g',
        'Ĥ'..='ħ' => 'h',
        'Ì'..='Ï' | 'ì'..='ï' | 'Ĩ'..='ı' => 'i',
        'Ĵ' | 'ĵ' => 'j',
        'Ķ' | 'ķ' => 'k',
        'Ĺ'..='ł' => 'l',
        'Ñ' | 'ñ' | 'Ń'..='ň' => 'n',
        'Ò'..='Ö' | 'Ø' | 'ò'..='ö' | 'ø' | 'Ō'..='ő' => 'o',
        'Ŕ'..='ř' => 'r',
        'Ś'..='š' => 's',
        'Ţ'..='ŧ' => 't',
        'Ù'..='Ü' | 'ù'..='ü' | 'Ũ'..='ų' => 'u',
        'Ŵ' | 'ŵ' => 'w',
        'Ý' | 'ý' | 'ÿ' | 'Ŷ'..='Ÿ' => 'y',
        'Ź'..='ž' => 'z',
        _ => return None,
    })
}

// ---- Snippets ------------------------------------------------------------------------------------------------------------

/// The snippet of `text` (plain text, `plain`) for `q`: the first line that holds a phrase, else the first line with text,
/// its spaces joined; of a long line `SNIPPET_MAX` characters from a little before the match, cut on a space where there is
/// one, with "…" at an end it cut. And where the phrases are in it, in UTF-16 code units.
pub fn snippet(q: &Query, text: &str) -> (String, Vec<[usize; 2]>) {
    let lines: Vec<String> = text.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty()).collect();
    let (line, at) = lines.iter().find_map(|l| q.first_at(l).map(|at| (l.as_str(), at)))
        .unwrap_or_else(|| (lines.first().map_or("", String::as_str), 0));
    let cut = window(line, at);
    let ranges = q.places(&cut).into_iter().map(|(start, end)| {
        let from = cut[..start].encode_utf16().count();
        [from, from + cut[start..end].encode_utf16().count()]
    }).collect();
    (cut, ranges)
}

/// At most `SNIPPET_MAX` characters of `line` around byte `at`, with "…" where it was cut.
fn window(line: &str, at: usize) -> String {
    let chars: Vec<char> = line.chars().collect();
    let len = chars.len();
    if len <= SNIPPET_MAX {
        return line.to_string();
    }
    let at = line[..at].chars().count();
    let mut start = at.saturating_sub(SNIPPET_LEAD).min(len - SNIPPET_MAX);
    // from the start of a word, when one starts between there and the match
    if start > 0 && let Some(space) = chars[start..at].iter().position(|ch| *ch == ' ') {
        start += space + 1;
    }
    let mut end = (start + SNIPPET_MAX).min(len);
    // to the end of a word, when one ends after the match
    if end < len && let Some(space) = chars[at.max(start)..end].iter().rposition(|ch| *ch == ' ') {
        end = at.max(start) + space;
    }
    let mut out = String::new();
    if start > 0 {
        out.push('…');
    }
    out.extend(&chars[start..end]);
    let mut out = out.trim_end().to_string();
    if end < len {
        out.push('…');
    }
    out
}

/// Markdown as plain text, line by line: links and images as their text, without the marks of headings, quotes, lists,
/// bold, strike-through and code, and without the lines that open and close a code block. Backslash escapes as the
/// character.
pub fn plain(md: &str) -> String {
    let mut out = String::with_capacity(md.len());
    for line in md.lines() {
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            continue;
        }
        out.push_str(inline(block_marks(t)).trim_end());
        out.push('\n');
    }
    out
}

/// A line without the marks at its start: quotes (`>`), a heading's `#`s, a list's `-`, `*`, `+` or `1.`, and a task's box.
fn block_marks(mut t: &str) -> &str {
    loop {
        let before = t;
        if let Some(r) = t.strip_prefix('>') {
            t = r.trim_start();
        }
        let hashes = t.len() - t.trim_start_matches('#').len();
        if (1..=6).contains(&hashes) && t[hashes..].starts_with(' ') {
            t = t[hashes..].trim_start();
        }
        for mark in ["- ", "* ", "+ "] {
            if let Some(r) = t.strip_prefix(mark) {
                t = r.trim_start();
            }
        }
        let digits = t.len() - t.trim_start_matches(|ch: char| ch.is_ascii_digit()).len();
        if (1..=9).contains(&digits) && (t[digits..].starts_with(". ") || t[digits..].starts_with(") ")) {
            t = t[digits + 2..].trim_start();
        }
        for box_ in ["[ ] ", "[x] ", "[X] "] {
            if let Some(r) = t.strip_prefix(box_) {
                t = r.trim_start();
            }
        }
        if t == before {
            return t;
        }
    }
}

/// A line's text without the inline marks: `[text](target)` and `![text](target)` as their text, and no `**`, `__`, `~~` or
/// backticks.
fn inline(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < line.len() {
        let rest = &line[i..];
        let ch = rest.chars().next().unwrap_or(' ');
        if ch == '\\' && let Some(next) = rest[1..].chars().next().filter(char::is_ascii_punctuation) {
            out.push(next);
            i += 1 + next.len_utf8();
        } else if rest.starts_with("**") || rest.starts_with("__") || rest.starts_with("~~") {
            i += 2;
        } else if ch == '`' {
            i += 1;
        } else if (ch == '[' || rest.starts_with("![")) && let Some((text, len)) = link_at(rest) {
            out.push_str(&inline(text));
            i += len;
        } else {
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// A link (or an image) at the start of `s`: its text and how long it is (bytes). None when none starts there.
fn link_at(s: &str) -> Option<(&str, usize)> {
    let open = if s.starts_with("![") { 2 } else { 1 };
    let mut depth = 1;
    let mut close = None;
    let mut escaped = false;
    for (k, ch) in s[open..].char_indices() {
        match ch {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    close = Some(open + k);
                    break;
                }
            }
            _ => {}
        }
    }
    let close = close?;
    let target = s[close + 1..].strip_prefix('(')?;
    let mut depth = 1;
    for (k, ch) in target.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&s[open..close], close + 2 + k + 1));
                }
            }
            _ => {}
        }
    }
    None
}
