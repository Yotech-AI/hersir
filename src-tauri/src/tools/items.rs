//! GA-435: Hersir's items as MCP resources, on the connection of the Chief's CLI in the terminal (`GizaiTools::lists_items`,
//! any session). Claude Code lists them after `@` next to files, as `hersir:task://GA-12` with the name and description
//! beside it, matches what is typed after `@` against them (the name most), and attaches the one picked to the message:
//! the item as the read tool answers it (`read`).
//!
//! - `task://<identifier>`: every card that isn't archived, done and cancelled ones too; `<identifier> - <title>`,
//!   `<project name> · <column>`. Read: get_task's answer without its comments, runs and files.
//! - `project://<key>`: `<key> - <name>`, its client's name. Read: get_project's answer.
//! - `client://<id>`: its name, its legal name. Read: get_client's answer.
//! - `agent://<id>`: its name, its title else its role. Read: its row of list_agents.
//! - `person://<id>`: their name, `@<handle>`. Read: their row of list_people.
//! - `doc://<id>`: its title, `<project key> - <project name>`. Read: read_doc's answer, its text cut at `DOC_MAX` characters
//!   (`CUT`).
//!
//! An unknown or archived item is none (`resource not found`).
use gizai_core::items::Items;
use gizai_mcp::Item;
use serde_json::{Value, json};

use super::{Cx, args_of, err, read};
use crate::AppState;

/// The URI schemes, one per kind, in the order the list gives the kinds.
pub const TASK: &str = "task";
pub const PROJECT: &str = "project";
pub const CLIENT: &str = "client";
pub const AGENT: &str = "agent";
pub const PERSON: &str = "person";
pub const DOC: &str = "doc";

/// A doc's text in a read is cut after this many characters (`CUT`): read_doc gives all of it.
pub const DOC_MAX: usize = 20_000;

/// What a doc's text cut at `DOC_MAX` characters ends with, word for word as the card has it.
pub const CUT: &str = "… (cut: read_doc gives the rest)";

/// An item's URI: `task://GA-12`.
pub fn uri(scheme: &str, key: &str) -> String {
    format!("{scheme}://{key}")
}

/// Every item as a resource, in one list: the cards, then the projects, clients, agents, people and docs.
pub(crate) fn list(st: &AppState) -> Result<Vec<Item>, String> {
    gizai_core::items::list(&st.db).map(|all| resources(&all)).map_err(err)
}

/// The items as `resources/list` gives them.
pub fn resources(all: &Items) -> Vec<Item> {
    let item = |scheme: &str, key: &str, name: String, description: Option<String>| Item { uri: uri(scheme, key), name, description };
    let tasks = all.tasks.iter().map(|t| {
        let description = match &t.project {
            Some(p) => format!("{p} · {}", t.column),
            None => t.column.clone(),
        };
        item(TASK, &t.identifier, format!("{} - {}", t.identifier, t.title), Some(description))
    });
    let projects = all.projects.iter().map(|p| item(PROJECT, &p.key, format!("{} - {}", p.key, p.name), p.client.clone()));
    let clients = all.clients.iter().map(|c| item(CLIENT, &c.id, c.name.clone(), c.legal_name.clone()));
    let agents = all.agents.iter().map(|a| item(AGENT, &a.id, a.name.clone(), Some(a.title.clone().unwrap_or_else(|| a.role.clone()))));
    let people = all.people.iter().map(|p| item(PERSON, &p.id, p.name.clone(), p.handle.as_ref().map(|h| format!("@{h}"))));
    let docs = all.docs.iter().map(|d| item(DOC, &d.id, d.title.clone(), Some(format!("{} - {}", d.project_key, d.project_name))));
    tasks.chain(projects).chain(clients).chain(agents).chain(people).chain(docs).collect()
}

/// One item by its URI, as its read tool answers it (see the module); None for an unknown or archived item, and for a URI
/// of no kind of these. Looked up exactly (an identifier or key in any case), never by a part of a name as the tools do.
pub(crate) async fn read(cx: &Cx<'_>, uri: &str) -> Result<Option<Value>, String> {
    let Some((scheme, key)) = uri.split_once("://") else { return Ok(None) };
    let key = key.trim();
    if key.is_empty() {
        return Ok(None);
    }
    let db = cx.db();
    match scheme {
        TASK => {
            let id = match gizai_core::tasks::id_of(db, key) {
                Ok(id) => id,
                Err(gizai_core::Error::NotFound(_)) => return Ok(None),
                Err(e) => return Err(err(e)),
            };
            let t = gizai_core::tasks::get(db, &id).map_err(err)?;
            if t.archived_at.is_some() {
                return Ok(None);
            }
            read::task_only(cx, &t).map(Some)
        }
        PROJECT => {
            let projects = gizai_core::projects::list(db).map_err(err)?;
            let Some(p) = projects.iter().find(|p| p.key.eq_ignore_ascii_case(key)) else { return Ok(None) };
            read::get_project(cx, &args_of(json!({"project": p.id}))?).await.map(Some)
        }
        CLIENT => {
            if !gizai_core::clients::list(db).map_err(err)?.iter().any(|c| c.id == key) {
                return Ok(None);
            }
            read::get_client(cx, &args_of(json!({"client": key}))?).await.map(Some)
        }
        AGENT => Ok(row_of(read::list_agents(cx, &args_of(Value::Null)?)?, "agents", key)),
        PERSON => Ok(row_of(read::list_people(cx)?, "people", key)),
        DOC => {
            let all = gizai_core::items::list(db).map_err(err)?;
            if !all.docs.iter().any(|d| d.id == key) {
                return Ok(None);
            }
            let mut doc = read::read_doc(cx, &args_of(json!({"doc": key}))?)?;
            if let Some(body) = doc.pointer_mut("/doc/body_md") {
                *body = json!(cut(body.as_str().unwrap_or_default()));
            }
            Ok(Some(doc))
        }
        _ => Ok(None),
    }
}

/// The row of `list` (a list tool's answer) under `field` whose id is `id`.
fn row_of(mut list: Value, field: &str, id: &str) -> Option<Value> {
    let rows = list.get_mut(field)?.as_array_mut()?;
    let at = rows.iter().position(|r| r["id"] == id)?;
    Some(rows.swap_remove(at))
}

/// A doc's text for a read: as it is up to `DOC_MAX` characters; longer, its first `DOC_MAX` characters and then `CUT`.
pub fn cut(text: &str) -> String {
    match text.char_indices().nth(DOC_MAX) {
        Some((at, _)) => format!("{}{CUT}", &text[..at]),
        None => text.to_string(),
    }
}
