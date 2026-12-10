//! GA-435: Hersir's items as the Chief's Claude Code lists them after `@` (MCP resources, `src-tauri`'s `tools::items`):
//! every card that isn't archived, then each project, client, agent, person and doc, read at once with only what their
//! rows show. Each kind is the set the Chief's read tools find, in their order: the cards of `tasks::list` (done and
//! cancelled ones too), the projects of `projects::list`, the clients of `clients::list`, the agents of
//! `team::all_agents`, the people of `users::list`, and the docs of those projects (`docs::list`).
//!
//! Light on purpose: a connection that lists them reads them again each time Hersir's change counter moved (at most once
//! a second), to tell whether the list changed.
use crate::Result;
use crate::db::Db;
use rusqlite::Connection;

/// Every item, by kind.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Items {
    pub tasks: Vec<TaskItem>,
    pub projects: Vec<ProjectItem>,
    pub clients: Vec<ClientItem>,
    pub agents: Vec<AgentItem>,
    pub people: Vec<PersonItem>,
    pub docs: Vec<DocItem>,
}

/// A card that isn't archived, in the board's order (column, then place in it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskItem {
    pub identifier: String,
    pub title: String,
    /// Its project's name.
    pub project: Option<String>,
    /// Its column's name.
    pub column: String,
}

/// A project, the newest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectItem {
    pub key: String,
    pub name: String,
    /// Its client's name; None without a client.
    pub client: Option<String>,
}

/// A client, by name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientItem {
    pub id: String,
    pub name: String,
    pub legal_name: Option<String>,
}

/// An agent, in the order the agents were added (once, also when it is on more than one team).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentItem {
    pub id: String,
    pub name: String,
    /// Its job title.
    pub title: Option<String>,
    /// Its role's key: lead, backend, qa, …
    pub role: String,
}

/// A person (you and your colleagues), by name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonItem {
    pub id: String,
    pub name: String,
    /// What `@` names them by in Hersir's own text (memory notes, comments).
    pub handle: Option<String>,
}

/// A doc of a project (not a memory note), the newest project's first, then the doc changed last first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocItem {
    pub id: String,
    pub title: String,
    pub project_key: String,
    pub project_name: String,
}

/// Every item, in one read.
pub fn list(db: &Db) -> Result<Items> {
    db.read(|c| {
        Ok(Items { tasks: tasks(c)?, projects: projects(c)?, clients: clients(c)?, agents: agents(c)?, people: people(c)?, docs: docs(c)? })
    })
}

/// Some text: None for NULL or only spaces.
fn some(text: Option<String>) -> Option<String> {
    text.map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
}

/// As `tasks::list` without a filter: the same cards in the same order.
fn tasks(c: &Connection) -> Result<Vec<TaskItem>> {
    let mut st = c.prepare_cached(
        "SELECT t.identifier, t.title, p.name, s.name FROM tasks t JOIN workflow_states s ON s.id = t.state_id
         LEFT JOIN projects p ON p.id = t.project_id
         WHERE t.deleted_at IS NULL ORDER BY s.sort_key, t.sort_key",
    )?;
    let rows = st.query_map([], |r| Ok(TaskItem { identifier: r.get(0)?, title: r.get(1)?, project: r.get(2)?, column: r.get(3)? }))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// As `projects::list`.
fn projects(c: &Connection) -> Result<Vec<ProjectItem>> {
    let mut st = c.prepare_cached(
        "SELECT p.key, p.name, c.name FROM projects p LEFT JOIN clients c ON c.id = p.client_id
         WHERE p.deleted_at IS NULL ORDER BY p.number DESC",
    )?;
    let rows = st.query_map([], |r| Ok(ProjectItem { key: r.get(0)?, name: r.get(1)?, client: some(r.get(2)?) }))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// As `clients::list`.
fn clients(c: &Connection) -> Result<Vec<ClientItem>> {
    let mut st = c.prepare_cached("SELECT c.id, c.name, c.legal_name FROM clients c WHERE c.deleted_at IS NULL ORDER BY c.name COLLATE NOCASE")?;
    let rows = st.query_map([], |r| Ok(ClientItem { id: r.get(0)?, name: r.get(1)?, legal_name: some(r.get(2)?) }))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// As `team::all_agents`, each agent once.
fn agents(c: &Connection) -> Result<Vec<AgentItem>> {
    let mut st = c.prepare_cached(
        "SELECT a.id, a.name, a.title, m.role_key FROM team_members m JOIN actors a ON a.id = m.actor_id
         WHERE a.kind='agent' AND m.deleted_at IS NULL AND a.deleted_at IS NULL ORDER BY m.created_at",
    )?;
    let rows = st.query_map([], |r| Ok(AgentItem { id: r.get(0)?, name: r.get(1)?, title: some(r.get(2)?), role: r.get(3)? }))?;
    let mut agents: Vec<AgentItem> = vec![];
    for a in rows {
        let a = a?;
        if !agents.iter().any(|x| x.id == a.id) {
            agents.push(a);
        }
    }
    Ok(agents)
}

/// As `users::list`.
fn people(c: &Connection) -> Result<Vec<PersonItem>> {
    let mut st = c.prepare_cached("SELECT a.id, a.name, a.handle FROM actors a WHERE a.kind='person' AND a.deleted_at IS NULL ORDER BY a.name COLLATE NOCASE")?;
    let rows = st.query_map([], |r| Ok(PersonItem { id: r.get(0)?, name: r.get(1)?, handle: some(r.get(2)?) }))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// As `docs::list` for each project of `projects::list`.
fn docs(c: &Connection) -> Result<Vec<DocItem>> {
    let mut st = c.prepare_cached(
        "SELECT d.id, d.title, p.key, p.name FROM docs d JOIN projects p ON p.id = d.project_id
         WHERE d.kind = 'doc' AND d.deleted_at IS NULL AND p.deleted_at IS NULL ORDER BY p.number DESC, d.updated_at DESC, d.title",
    )?;
    let rows = st.query_map([], |r| Ok(DocItem { id: r.get(0)?, title: r.get(1)?, project_key: r.get(2)?, project_name: r.get(3)? }))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}
