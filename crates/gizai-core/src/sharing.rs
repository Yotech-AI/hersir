//! HT-135: the sharing schema, `crates/gizai-core/sharing-schema.json`: what a project shared with a Hersir Cloud
//! workspace sends (`shared`), and every other table and column, which never leaves this computer (`local`). Hersir
//! Cloud copies the file and pins its SHA-256 (`sharing-schema.sha256`); `cloud_share` (HT-136) makes the capture triggers from it.
//! `docs/teams.md` says what the file holds and how to change it.
//!
//! This is only the reader: the triggers, the outbox and the migration are `cloud_share`'s and 0034's.

use std::collections::{BTreeMap, BTreeSet};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{Error, Result};

/// The file, byte for byte as it is in the repository.
pub const FILE: &str = include_str!("../sharing-schema.json");

/// The file's pinned SHA-256: one line of lower-case hex, as written in `sharing-schema.sha256`.
const PINNED: &str = include_str!("../sharing-schema.sha256");

/// Tables `shared` names before a migration makes them: none since HT-136's migration made `run_summaries`.
pub const TABLES_TO_COME: &[&str] = &[];

/// A member's role in a workspace (decision 0005, T5). A viewer reads and never writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Owner,
    Admin,
    Member,
    Viewer,
}

/// The kind of change a role may make to a shared row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Insert,
    Update,
    Delete,
}

/// The roles that may make each kind of change to a shared table's rows. Hersir Cloud may narrow a member further
/// (the cards they made, the projects they shared: research 3.4); no role outside these lists may.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Write {
    pub insert: Vec<Role>,
    pub update: Vec<Role>,
    pub delete: Vec<Role>,
}

/// One table on `shared`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SharedTable {
    /// The primary key's column; a key of several columns names them in order, joined by commas (`task_id,label_id`).
    pub key: String,
    /// Which project a row belongs to: a column, or a path (`ProjectPath`).
    pub project: String,
    /// The columns a row sends besides its key.
    pub fields: Vec<String>,
    pub write: Write,
}

/// Where a shared row's project comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectPath<'a> {
    /// `project_id`: this column holds the project's id (`id` on `projects` itself).
    Column(&'a str),
    /// `task_id→tasks.project_id`: this row's `column` is the key of a row of `table`, whose `target` holds the project's id.
    Via { column: &'a str, table: &'a str, target: &'a str },
    /// `team_id←projects.team_id`: the rows of `table` whose `target` is this row's `column`; their project is this row's.
    /// On `projects` that is the project itself, on another table its own `project`. A row may so be in several projects.
    Back { column: &'a str, table: &'a str, target: &'a str },
}

/// The whole file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SharingSchema {
    /// Raised with every change to the file, with a new `sharing-schema.sha256`.
    pub version: u32,
    pub shared: BTreeMap<String, SharedTable>,
    pub local: BTreeMap<String, Vec<String>>,
}

/// The SHA-256 of `bytes`, 64 lower-case hex digits.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// The SHA-256 of `FILE`.
pub fn file_sha256() -> String {
    sha256_hex(FILE.as_bytes())
}

/// What `sharing-schema.sha256` says, without its line end.
pub fn pinned_sha256() -> &'static str {
    PINNED.trim_end_matches(['\n', '\r'])
}

impl SharedTable {
    /// The key's columns, in order.
    pub fn key_columns(&self) -> Vec<&str> {
        self.key.split(',').collect()
    }

    /// Every column a row sends: its key's, then its fields.
    pub fn columns(&self) -> Vec<&str> {
        self.key_columns().into_iter().chain(self.fields.iter().map(String::as_str)).collect()
    }

    /// The project's column or path, read; None when `project` isn't one of the forms of `ProjectPath`.
    pub fn project_path(&self) -> Option<ProjectPath<'_>> {
        let p = self.project.as_str();
        for (arrow, back) in [('→', false), ('←', true)] {
            if let Some((column, rest)) = p.split_once(arrow) {
                let (table, target) = rest.split_once('.')?;
                if ![column, table, target].iter().all(|s| is_name(s)) {
                    return None;
                }
                return Some(if back { ProjectPath::Back { column, table, target } } else { ProjectPath::Via { column, table, target } });
            }
        }
        is_name(p).then_some(ProjectPath::Column(p))
    }

    /// The roles that may make `op`.
    pub fn writers(&self, op: Op) -> &[Role] {
        match op {
            Op::Insert => &self.write.insert,
            Op::Update => &self.write.update,
            Op::Delete => &self.write.delete,
        }
    }

    /// Whether `role` may make `op` to this table's rows (never a viewer).
    pub fn may(&self, role: Role, op: Op) -> bool {
        self.writers(op).contains(&role)
    }
}

/// A table's or a column's name: lower-case letters, digits and `_`, starting with a letter.
fn is_name(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_lowercase()) && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

impl SharingSchema {
    /// The schema this build carries (`FILE`).
    pub fn load() -> Result<SharingSchema> {
        Self::parse(FILE)
    }

    /// `text` read as a sharing schema: the contract's shape and nothing more (an unknown key, or a role other than
    /// owner, admin, member and viewer, is refused), `version` 1 or more, no viewer on a `write` list, each column once
    /// per list, and each `project` a column or a path to columns that are shared. The error names what is wrong.
    pub fn parse(text: &str) -> Result<SharingSchema> {
        let schema: SharingSchema = serde_json::from_str(text)
            .map_err(|e| Error::Invalid(format!("sharing-schema.json doesn't have the sharing schema's shape: {e}")))?;
        let problems = schema.shape_problems();
        if problems.is_empty() {
            Ok(schema)
        } else {
            Err(Error::Invalid(format!("sharing-schema.json: {}", problems.join("; "))))
        }
    }

    fn shape_problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.version < 1 {
            out.push("version must be 1 or more".to_string());
        }
        for (table, t) in &self.shared {
            if !is_name(table) {
                out.push(format!("shared has a table named {table:?}, which isn't a table's name"));
            }
            for (op, name) in [(Op::Insert, "insert"), (Op::Update, "update"), (Op::Delete, "delete")] {
                if t.writers(op).contains(&Role::Viewer) {
                    out.push(format!("shared.{table}.write.{name} has viewer: a viewer never writes"));
                }
                let roles = t.writers(op);
                if roles.iter().collect::<BTreeSet<_>>().len() != roles.len() {
                    out.push(format!("shared.{table}.write.{name} names a role twice"));
                }
            }
            let mut seen = BTreeSet::new();
            for c in t.columns() {
                if !is_name(c) {
                    out.push(format!("shared.{table} has a column named {c:?}, which isn't a column's name"));
                } else if !seen.insert(c) {
                    out.push(format!("shared.{table} lists {table}.{c} twice"));
                }
            }
            match t.project_path() {
                None => out.push(format!("shared.{table}.project {:?} is neither a column nor a path like task_id→tasks.project_id", t.project)),
                Some(ProjectPath::Column(c)) => {
                    if !seen.contains(c) {
                        out.push(format!("shared.{table}.project {c} isn't one of the columns {table} sends"));
                    }
                    if table == "projects" && c != t.key {
                        out.push(format!("shared.projects.project must be its key, {}", t.key));
                    }
                }
                Some(ProjectPath::Via { column, table: to, target } | ProjectPath::Back { column, table: to, target }) => {
                    if !seen.contains(column) {
                        out.push(format!("shared.{table}.project starts at {column}, which isn't one of the columns {table} sends"));
                    }
                    match self.shared.get(to) {
                        None => out.push(format!("shared.{table}.project goes through {to}, which isn't on shared")),
                        Some(other) if !other.columns().contains(&target) => {
                            out.push(format!("shared.{table}.project ends at {to}.{target}, which {to} doesn't send"))
                        }
                        Some(_) => {}
                    }
                }
            }
        }
        for (table, cols) in &self.local {
            if !is_name(table) {
                out.push(format!("local has a table named {table:?}, which isn't a table's name"));
            }
            let mut seen = BTreeSet::new();
            for c in cols {
                if !is_name(c) {
                    out.push(format!("local.{table} has a column named {c:?}, which isn't a column's name"));
                } else if !seen.insert(c.as_str()) {
                    out.push(format!("local lists {table}.{c} twice"));
                }
            }
        }
        out
    }

    /// The shared table `table`, if it is on `shared`.
    pub fn table(&self, table: &str) -> Option<&SharedTable> {
        self.shared.get(table)
    }

    /// Whether `table.column` is on `shared` (its key or one of its fields).
    pub fn is_shared(&self, table: &str, column: &str) -> bool {
        self.shared.get(table).is_some_and(|t| t.columns().contains(&column))
    }

    /// Whether `table.column` is on `local`.
    pub fn is_local(&self, table: &str, column: &str) -> bool {
        self.local.get(table).is_some_and(|cols| cols.iter().any(|c| c == column))
    }

    /// What is wrong between this schema and the database `conn` holds, one sentence each, naming the table and column
    /// (empty when nothing is): a column of the database on neither list, a column on both, and a table or column a
    /// list names that the database doesn't have (`TABLES_TO_COME` aside). The database's tables are its own and its
    /// virtual ones (search), not SQLite's (`sqlite_…`) nor a virtual table's shadow tables; their columns include
    /// generated ones, not a virtual table's hidden ones.
    pub fn database_problems(&self, conn: &Connection) -> Result<Vec<String>> {
        let db = database_columns(conn)?;
        let mut out = Vec::new();
        for (table, t) in &self.shared {
            for c in t.columns() {
                if self.is_local(table, c) {
                    out.push(format!("{table}.{c} is on both lists of sharing-schema.json: keep it on one, shared or local"));
                }
            }
        }
        for (table, cols) in &db {
            for c in cols {
                if !self.is_shared(table, c) && !self.is_local(table, c) {
                    out.push(format!(
                        "{table}.{c} is on neither list of sharing-schema.json: put it on local, or on shared in a reviewed card that raises version"
                    ));
                }
            }
        }
        let listed = self
            .shared
            .iter()
            .map(|(table, t)| (table, t.columns(), "shared"))
            .chain(self.local.iter().map(|(table, cols)| (table, cols.iter().map(String::as_str).collect(), "local")));
        for (table, cols, list) in listed {
            match db.get(table.as_str()) {
                None if list == "shared" && TABLES_TO_COME.contains(&table.as_str()) => {}
                None => out.push(format!("sharing-schema.json's {list} names the table {table}, which the database doesn't have")),
                Some(have) => {
                    for c in cols {
                        if !have.iter().any(|h| h == c) {
                            out.push(format!("sharing-schema.json's {list} names {table}.{c}, which the database doesn't have"));
                        }
                    }
                }
            }
        }
        Ok(out)
    }
}

/// Every table of the database's main schema with its columns, in the order the table has them.
fn database_columns(conn: &Connection) -> Result<BTreeMap<String, Vec<String>>> {
    let tables: Vec<String> = conn
        .prepare("SELECT name FROM pragma_table_list WHERE schema = 'main' AND type IN ('table', 'virtual') ORDER BY name")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut out = BTreeMap::new();
    let mut cols = conn.prepare("SELECT name FROM pragma_table_xinfo(?1) WHERE hidden <> 1 ORDER BY cid")?;
    for table in tables.into_iter().filter(|t| !t.starts_with("sqlite_")) {
        let names: Vec<String> = cols.query_map([&table], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        out.insert(table, names);
    }
    Ok(out)
}
