//! HT-136: sharing a project with a Hersir Cloud workspace, on this computer's side (research 3.1, 3.2, 3.6 and 5.2).
//! No network: the app sends what waits here with `gizai_cloud_client::workspaces`.
//!
//! - **Capture**: at start, `install_capture` makes one TEMP trigger per shared table and kind of change on the writer's
//!   connection, from `sharing-schema.json` (`sharing::SharingSchema`). A trigger adds a change to `cloud_outbox` in the
//!   same transaction as the write, only for a row of a project shared with a workspace (`cloud_projects`: `host` on the
//!   computer that shared it, and since HT-139 `copy` on a member's computer, which writes too),
//!   only the schema's fields (an insert all of them, an update the ones that changed), with the row's `version` before
//!   the write, and only while capture is on (`without_capture` turns it off while Hersir applies the server's changes,
//!   phase 3). A table another one reaches backwards (a label through a card's labels, a client or the columns through
//!   the project) is sent whole when a shared row comes to point at it, before that row. The write code doesn't change.
//! - **The outbox**: `waiting` gives the changes to send, oldest first; `sent` and `refuse` record Hersir Cloud's answer;
//!   `outbox` lists what hasn't gone (waiting or refused, with its reason) as the window shows it; `retry` and
//!   `drop_change` are its Try again and Drop.
//! - **Versions** (HT-186; PROTOCOL.md, *Conflicts*): Hersir Cloud counts a row's versions itself, one more with each
//!   change it takes. A shared card's `version` here is Hersir Cloud's, as of this computer's place in the feed
//!   (`cloud_copy` raises it with each change of the feed); a write here leaves it (`VERSION_TRIGGER`). Only a card's
//!   description and acceptance criteria are checked against it (`LONG_TEXTS`), so only their changes go with a
//!   `base_version` (`set_bases`).
//! - **The secret check** (3.6): `looks_secret` finds the secret shapes Hersir Cloud refuses (private keys, `sk-ant-` and
//!   other API keys, GitHub and AWS keys, `.env` lines with long random values) in a change's text before it is sent;
//!   `secret_sentence` is what the outbox shows instead. What hangs on a row held back (a card's comments) waits with it,
//!   and goes after it (`settle_held`, `retry`).
//! - **Sharing**: `share_begin` marks a project shared and gives its rows as Hersir Cloud takes them (`project_rows`),
//!   rows that look secret held back; `share_undo` and `unshare` stop it again. The workspaces open on this computer are
//!   `cloud_workspaces` (`open_workspace`, `close_workspace`).
//! - **Run summaries** (3.2): a run of a shared project's card keeps its `run_summaries` row up to date when it starts,
//!   gets its last commit and ends (`touch_run_summary`), and the capture sends it.
use std::collections::BTreeMap;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::db::{Db, Writer};
use crate::sharing::{ProjectPath, SharedTable, SharingSchema};
use crate::{Error, Result, ids};

/// Whether capture is on: off while `temp.cloud_capture_off` has a row (`without_capture`).
const CAPTURE_ON: &str = "NOT EXISTS (SELECT 1 FROM temp.cloud_capture_off)";
/// Now, in ms, in SQL.
const NOW_MS: &str = "CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)";
/// A new change's id in SQL: a random UUID (version 4).
const NEW_ID: &str = "lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-' || \
                      substr('89ab', 1 + (abs(random()) % 4), 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6)))";
/// How much of a run's summary is shared: "short summaries of its runs".
pub const SUMMARY_CHARS: i64 = 2000;
/// Sent changes are kept this long, then dropped (`prune_sent`).
pub const KEEP_SENT_MS: i64 = 7 * 24 * 60 * 60 * 1000;

/// HT-186: the card texts Hersir Cloud checks a change of against the version it was based on.
const LONG_TEXTS: [&str; 2] = ["description_md", "acceptance_md"];

/// HT-186: a shared card's `version` is Hersir Cloud's: a write here, which adds one to it as to any row's, leaves it as it
/// is. A card made in a shared project has none there until Hersir Cloud took it: 0, which the second trigger writes and the
/// first leaves (any other write here adds one, so it never gives 0).
const VERSION_TRIGGER: &str = "
DROP TRIGGER IF EXISTS temp.cloud_version_update;
DROP TRIGGER IF EXISTS temp.cloud_version_insert;
CREATE TEMP TRIGGER cloud_version_update AFTER UPDATE ON main.tasks
WHEN NEW.version IS NOT OLD.version AND NEW.version <> 0 AND NOT EXISTS (SELECT 1 FROM temp.cloud_capture_off)
     AND EXISTS (SELECT 1 FROM cloud_projects WHERE project_id = NEW.project_id) BEGIN
  UPDATE tasks SET version = OLD.version WHERE id = NEW.id;
END;
CREATE TEMP TRIGGER cloud_version_insert AFTER INSERT ON main.tasks
WHEN NOT EXISTS (SELECT 1 FROM temp.cloud_capture_off) AND EXISTS (SELECT 1 FROM cloud_projects WHERE project_id = NEW.project_id) BEGIN
  UPDATE tasks SET version = 0 WHERE id = NEW.id;
END;
";

/// The refusal's error for a change the secret check held back, as Hersir Cloud's own check names it.
pub const LOOKS_SECRET: &str = "looks_secret";

// ---- the capture ----

/// Makes the capture's TEMP triggers on `conn` (the writer's connection), from the sharing schema this build carries.
/// TEMP: they live with the connection, are made again at every start from the schema as it is then, and are never in
/// the database file, a snapshot or a backup.
pub fn install_capture(conn: &Connection) -> Result<()> {
    let schema = SharingSchema::load()?;
    let mut sql = String::from("CREATE TEMP TABLE IF NOT EXISTS cloud_capture_off(x);\n");
    for (table, t) in &schema.shared {
        let has_version: bool = conn.query_row(
            "SELECT count(*) > 0 FROM pragma_table_info(?1) WHERE name = 'version'", [table], |r| r.get(0))?;
        sql.push_str(&triggers(&schema, table, t, has_version));
    }
    sql.push_str(VERSION_TRIGGER);
    conn.execute_batch(&sql)?;
    Ok(())
}

/// Runs `f` with capture off: the writes it makes aren't sent (Hersir applying Hersir Cloud's own changes, phase 3).
pub fn without_capture<T>(w: &Writer, f: impl FnOnce(&Writer) -> Result<T>) -> Result<T> {
    w.conn().execute("INSERT INTO temp.cloud_capture_off(x) VALUES (1)", [])?;
    let out = f(w);
    w.conn().execute("DELETE FROM temp.cloud_capture_off", [])?;
    out
}

/// `"name"`: a table's or column's name in SQL.
pub(crate) fn q(name: &str) -> String {
    format!("\"{name}\"")
}

/// A row's id as the outbox and Hersir Cloud have it: its key's column, or its key's columns joined by commas.
pub(crate) fn row_id_sql(t: &SharedTable, r: &str) -> String {
    t.key_columns().iter().map(|c| format!("{r}.{}", q(c))).collect::<Vec<_>>().join(" || ',' || ")
}

/// `json_object(…)` of every column a row of `t` sends (its key's and its fields), from row `r`.
pub(crate) fn all_cols_sql(t: &SharedTable, r: &str) -> String {
    let pairs: Vec<String> = t.columns().iter().map(|c| format!("'{c}', {r}.{}", q(c))).collect();
    format!("json_object({})", pairs.join(", "))
}

/// The condition that the row `r` of `table` is in the project `cp` (an SQL expression: a column or a parameter), by
/// the table's `project` in the schema. `depth` names the nested rows of a path backwards apart.
pub(crate) fn in_project(schema: &SharingSchema, table: &str, r: &str, cp: &str, depth: usize) -> String {
    let Some(t) = schema.table(table) else { return "0".into() };
    match t.project_path() {
        Some(ProjectPath::Column(c)) => format!("{cp} = {r}.{}", q(c)),
        Some(ProjectPath::Via { column, table: to, target }) => {
            let key = schema.table(to).map(|o| o.key.clone()).unwrap_or_else(|| "id".into());
            format!("{cp} IN (SELECT {} FROM {} WHERE {} = {r}.{})", q(target), q(to), q(&key), q(column))
        }
        Some(ProjectPath::Back { column, table: to, target }) if to == "projects" => {
            format!("{cp} IN (SELECT \"id\" FROM \"projects\" WHERE {} = {r}.{})", q(target), q(column))
        }
        Some(ProjectPath::Back { column, table: to, target }) => {
            let x = format!("x{depth}");
            format!("EXISTS (SELECT 1 FROM {} AS {x} WHERE {x}.{} = {r}.{} AND {})", q(to), q(target), q(column),
                    in_project(schema, to, &x, cp, depth + 1))
        }
        None => "0".into(),
    }
}

/// The tables that `table` points at backwards: each `(other, its column, table's column)` where `other`'s project is a
/// path back through `table` (a label through `task_labels.label_id`, a client through `projects.client_id`).
fn pointed_at<'a>(schema: &'a SharingSchema, table: &str) -> Vec<(&'a str, &'a SharedTable, String, String)> {
    let mut out = Vec::new();
    for (other, t) in &schema.shared {
        if let Some(ProjectPath::Back { column, table: from, target }) = t.project_path()
            && from == table
        {
            out.push((other.as_str(), t, column.to_string(), target.to_string()));
        }
    }
    out
}

/// The outbox's insert of one change, from `FROM`/`WHERE` parts: grouped by workspace, so a row in two shared projects
/// of one workspace goes once.
fn outbox_insert(tbl: &str, row_id: &str, op: &str, cols: &str, base: &str, from: &str, cond: &str, group: &str) -> String {
    format!(
        "  INSERT INTO cloud_outbox(id, workspace_id, project_id, tbl, row_id, op, cols_json, base_version, created_at)\n  \
         SELECT {NEW_ID}, cp.workspace_id, min(cp.project_id), '{tbl}', {row_id}, {op}, {cols}, {base}, {NOW_MS}\n  \
         FROM {from} WHERE {CAPTURE_ON} AND {cond}\n  GROUP BY cp.workspace_id{group};\n"
    )
}

/// The statements that send, whole and first, the rows of the tables `table`'s row `NEW` points at backwards; `only`
/// narrows them (an update: when the column that points changed).
fn pointed_rows(schema: &SharingSchema, table: &str, only: impl Fn(&str) -> String) -> String {
    let mut sql = String::new();
    for (other, t, column, target) in pointed_at(schema, table) {
        let cond = format!("{} AND {}", in_project(schema, table, "NEW", "cp.project_id", 0), only(&target));
        let group: String = t.key_columns().iter().map(|c| format!(", o.{}", q(c))).collect();
        sql.push_str(&outbox_insert(other, &row_id_sql(t, "o"), "'insert'", &all_cols_sql(t, "o"), "NULL",
            &format!("cloud_projects cp JOIN {} AS o ON o.{} = NEW.{}", q(other), q(&column), q(&target)), &cond, &group));
    }
    sql
}

/// The three triggers of one shared table.
fn triggers(schema: &SharingSchema, table: &str, t: &SharedTable, has_version: bool) -> String {
    let name = |op: &str| format!("cloud_capture_{table}_{op}");
    // a card: also the version its row was put back to by a refusal that hasn't been settled yet (`cloud_copy::roll_back`)
    let base = |r: &str| match (table, has_version) {
        ("tasks", _) => format!(
            "max({r}.\"version\", coalesce((SELECT max(o.base_version) FROM cloud_outbox o WHERE o.workspace_id = cp.workspace_id \
             AND o.tbl = 'tasks' AND o.row_id = {r}.id AND o.sent_at IS NULL AND o.refused_json IS NOT NULL), 0))"),
        (_, true) => format!("{r}.\"version\""),
        _ => "NULL".into(),
    };
    let mut sql = String::new();
    for op in ["insert", "update", "delete"] {
        sql.push_str(&format!("DROP TRIGGER IF EXISTS temp.{};\n", name(op)));
    }
    // insert: every column, after the rows it points at
    sql.push_str(&format!("CREATE TEMP TRIGGER {} AFTER INSERT ON main.{} BEGIN\n", name("insert"), q(table)));
    sql.push_str(&pointed_rows(schema, table, |_| "1".into()));
    sql.push_str(&outbox_insert(table, &row_id_sql(t, "NEW"), "'insert'", &all_cols_sql(t, "NEW"), "NULL", "cloud_projects cp",
        &in_project(schema, table, "NEW", "cp.project_id", 0), ""));
    sql.push_str("END;\n");
    // update: the fields that changed; a row that came into a shared project goes whole, one that left it is deleted there
    let targets: Vec<String> = pointed_at(schema, table).into_iter().map(|(_, _, _, target)| target).collect();
    let changed: Vec<String> = t.fields.iter().chain(targets.iter()).map(|f| format!("OLD.{0} IS NOT NEW.{0}", q(f))).collect();
    if !changed.is_empty() {
        let fields_changed: Vec<String> = t.fields.iter().map(|f| format!("OLD.{0} IS NOT NEW.{0}", q(f))).collect();
        let only_changed: Vec<String> = t.fields.iter()
            .map(|f| format!("SELECT '{f}' AS k, NEW.{0} AS v WHERE OLD.{0} IS NOT NEW.{0}", q(f))).collect();
        let was_in = in_project(schema, table, "OLD", "cp.project_id", 0);
        let is_in = in_project(schema, table, "NEW", "cp.project_id", 0);
        sql.push_str(&format!("CREATE TEMP TRIGGER {} AFTER UPDATE ON main.{} WHEN {} BEGIN\n", name("update"), q(table), changed.join(" OR ")));
        sql.push_str(&pointed_rows(schema, table, |target| format!("OLD.{0} IS NOT NEW.{0}", q(target))));
        if !fields_changed.is_empty() {
            let cols = format!("CASE WHEN {was_in} THEN (SELECT json_group_object(k, v) FROM ({})) ELSE {} END",
                               only_changed.join(" UNION ALL "), all_cols_sql(t, "NEW"));
            let op = format!("CASE WHEN {was_in} THEN 'update' ELSE 'insert' END");
            sql.push_str(&outbox_insert(table, &row_id_sql(t, "NEW"), &op, &cols, &base("OLD"), "cloud_projects cp",
                &format!("({}) AND {is_in}", fields_changed.join(" OR ")), ""));
        }
        let left = format!("{was_in} AND NOT ({is_in})");
        sql.push_str(&outbox_insert(table, &row_id_sql(t, "OLD"), "'delete'", "NULL", &base("OLD"), "cloud_projects cp", &left, ""));
        sql.push_str("END;\n");
    }
    // delete
    sql.push_str(&format!("CREATE TEMP TRIGGER {} AFTER DELETE ON main.{} BEGIN\n", name("delete"), q(table)));
    sql.push_str(&outbox_insert(table, &row_id_sql(t, "OLD"), "'delete'", "NULL", &base("OLD"), "cloud_projects cp",
        &in_project(schema, table, "OLD", "cp.project_id", 0), ""));
    sql.push_str("END;\n");
    sql
}

/// Every row of the project `project_id` that a share sends, by shared table, each as the JSON of its schema columns
/// (key and fields), as `POST /workspaces/{ws}/projects` takes them; a table with none is left out.
pub fn project_rows(conn: &Connection, project_id: &str) -> Result<BTreeMap<String, Vec<Value>>> {
    let schema = SharingSchema::load()?;
    let mut out = BTreeMap::new();
    for (table, t) in &schema.shared {
        let sql = format!("SELECT {} FROM {} AS r WHERE {}", all_cols_sql(t, "r"), q(table), in_project(&schema, table, "r", "?1", 0));
        let mut st = conn.prepare(&sql)?;
        let rows: Vec<Value> = st.query_map([project_id], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?.into_iter().filter_map(|s| serde_json::from_str(&s).ok()).collect();
        if !rows.is_empty() {
            out.insert(table.clone(), rows);
        }
    }
    Ok(out)
}

// ---- the secret check (research 3.6) ----

/// What the outbox says of a change the secret check held back, by its table (3.6's sentence for a comment).
pub fn secret_sentence(tbl: &str) -> &'static str {
    match tbl {
        "comments" => "This comment looks like it holds a secret, so Hersir didn't share it. Edit it, or keep it on this computer.",
        "tasks" => "This card looks like it holds a secret, so Hersir didn't share it. Edit it, or keep it on this computer.",
        "run_summaries" => "This run's summary looks like it holds a secret, so Hersir didn't share it. Edit it, or keep it on this computer.",
        "projects" => "This project's goal looks like it holds a secret, so Hersir didn't share it. Edit it, or keep it on this computer.",
        _ => "This change looks like it holds a secret, so Hersir didn't share it. Edit it, or keep it on this computer.",
    }
}

/// Whether any text of a change's columns looks like it holds a secret (`looks_secret`).
pub fn cols_look_secret(cols: &Value) -> bool {
    match cols {
        Value::String(s) => looks_secret(s),
        Value::Object(m) => m.values().any(cols_look_secret),
        Value::Array(a) => a.iter().any(cols_look_secret),
        _ => false,
    }
}

/// Whether `text` holds a well-known secret's shape (Gitleaks' rules, MIT, as a starting list): a private key's block,
/// an Anthropic key (`sk-ant-`), an OpenAI, Stripe or Slack key, a GitHub, GitLab or npm token, an AWS or Google key, or a
/// `.env`-style `KEY=value` line whose value is long and random. HT-186: every shape Hersir Cloud refuses (PROTOCOL.md,
/// *The secret check*), so one never leaves this computer to be refused there, and a few more.
pub fn looks_secret(text: &str) -> bool {
    if text.contains("-----BEGIN") && text.contains("PRIVATE KEY") {
        return true;
    }
    if refused_shape(text) {
        return true;
    }
    let token = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    for word in text.split(|c: char| !token(c)).filter(|w| w.len() >= 16) {
        let rest_len = |prefix: &str| word.strip_prefix(prefix).map(str::len);
        let alnum_after = |prefix: &str| word.strip_prefix(prefix).map(|r| r.chars().take_while(char::is_ascii_alphanumeric).count());
        if rest_len("sk-ant-").is_some_and(|n| n >= 20)
            || ["ghp_", "gho_", "ghu_", "ghs_", "ghr_"].iter().any(|p| alnum_after(p).is_some_and(|n| n >= 36))
            || rest_len("github_pat_").is_some_and(|n| n >= 22)
            || ["sk_live_", "rk_live_", "sk_test_"].iter().any(|p| alnum_after(p).is_some_and(|n| n >= 16))
            || ["xoxb-", "xoxp-", "xoxa-", "xoxr-", "xoxs-"].iter().any(|p| rest_len(p).is_some_and(|n| n >= 10))
            || (word.starts_with("sk-") && !word.starts_with("sk-ant-") && word.len() >= 40 && random_enough(&word[3..]))
            || ((word.starts_with("AKIA") || word.starts_with("ASIA")) && word.len() == 20
                && word[4..].chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()))
        {
            return true;
        }
    }
    text.split(['\n', '\r', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}']).any(env_line_secret)
}

/// HT-186: Hersir Cloud's token shapes (its `SecretCheck`): a prefix at the start of a word, and what follows it.
fn refused_shape(text: &str) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let dashed = |c: char| word(c) || c == '-';
    // the texts after each `prefix` that starts a word
    let after = |prefix: &'static str| {
        text.match_indices(prefix).filter(move |(i, _)| !text[..*i].ends_with(word)).map(move |(i, p)| &text[i + p.len()..])
    };
    let run = |s: &str, of: &dyn Fn(char) -> bool| s.chars().take_while(|c| of(*c)).count();
    // exactly `n` characters, ending where a word does
    let exact = |s: &str, n: usize, of: &dyn Fn(char) -> bool| {
        let mut chars = s.chars();
        let taken: Vec<char> = chars.by_ref().take(n).collect();
        taken.len() == n && taken.iter().all(|c| of(*c)) && taken.last().is_some_and(|c| word(*c)) != chars.next().is_some_and(word)
    };
    let alnum = |c: char| c.is_ascii_alphanumeric();
    let aws = |c: char| c.is_ascii_uppercase() || ('2'..='7').contains(&c);
    ["sk-ant-", "sk-proj-", "sk-svcacct-", "sk-admin-", "glpat-"].iter().any(|p| after(p).any(|s| run(s, &dashed) >= 20))
        || after("sk-").any(|s| s.get(20..28) == Some("T3BlbkFJ") && run(s, &alnum) >= 48)
        || ["ghp_", "gho_", "ghu_", "ghs_", "ghr_"].iter().any(|p| after(p).any(|s| run(s, &alnum) >= 36))
        || after("github_pat_").any(|s| run(s, &word) >= 50)
        || ["AKIA", "ASIA", "ABIA", "ACCA"].iter().any(|p| after(p).any(|s| exact(s, 16, &aws)))
        || after("A3T").any(|s| s.starts_with(|c: char| c.is_ascii_uppercase() || c.is_ascii_digit()) && exact(&s[1..], 16, &aws))
        || after("AIza").any(|s| exact(s, 35, &dashed))
        || ["xoxa-", "xoxb-", "xoxp-", "xoxo-", "xoxs-", "xoxr-"].iter().any(|p| after(p).any(|s| run(s, &|c| alnum(c) || c == '-') >= 10))
        || ["sk_live_", "sk_test_", "rk_live_", "rk_test_"].iter().any(|p| after(p).any(|s| run(s, &alnum) >= 20))
        || after("npm_").any(|s| exact(s, 36, &alnum))
}

/// `KEY=value` (or `export KEY="value"`) with an upper-case name and a value of 20 or more characters of a key's alphabet
/// that looks random (letters and digits mixed, many different characters). HT-186: as Hersir Cloud, not a link, a hash
/// in hex (a commit), or a slug or path in lower case (a branch).
fn env_line_secret(line: &str) -> bool {
    let line = line.trim();
    let line = line.strip_prefix("export").filter(|l| l.starts_with(char::is_whitespace)).unwrap_or(line).trim_start();
    let Some((name, value)) = line.split_once('=') else { return false };
    let name = name.trim_end();
    if !name.starts_with(|c: char| c.is_ascii_uppercase() || c == '_')
        || !name.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
    {
        return false;
    }
    let value = value.trim();
    let value = value.strip_suffix(';').unwrap_or(value).trim_end();
    let value = value.strip_prefix(['"', '\'']).unwrap_or(value);
    let value = value.strip_suffix(['"', '\'']).unwrap_or(value);
    let slug = !value.contains(|c: char| c.is_ascii_uppercase()) && value.contains(['-', '/', '.']);
    value.len() >= 20 && value.chars().all(|c| c.is_ascii_alphanumeric() || "+/=_.:~-".contains(c))
        && !value.contains("://") && !slug && !value.chars().all(|c| c.is_ascii_hexdigit()) && random_enough(value)
}

/// Letters and digits mixed, and at least 3.5 bits of entropy per character: a key, not a word or a path.
fn random_enough(s: &str) -> bool {
    let has_digit = s.chars().any(|c| c.is_ascii_digit());
    let has_alpha = s.chars().any(|c| c.is_ascii_alphabetic());
    if !has_digit || !has_alpha || s.is_empty() {
        return false;
    }
    let mut counts = BTreeMap::new();
    for c in s.chars() {
        *counts.entry(c).or_insert(0usize) += 1;
    }
    let n = s.chars().count() as f64;
    let bits: f64 = counts.values().map(|&k| { let p = k as f64 / n; -p * p.log2() }).sum();
    bits >= 3.5
}

// ---- the workspaces open here ----

/// A workspace open on this computer (`cloud_workspaces`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenWorkspace {
    pub id: String,
    pub name: String,
    pub role: String,
    pub member_id: String,
    pub opened_at: i64,
    pub last_seq: i64,
    pub sharing_version: i64,
}

pub fn open_workspaces(db: &Db) -> Result<Vec<OpenWorkspace>> {
    db.read(|c| {
        let mut st = c.prepare("SELECT id, name, role, member_id, opened_at, last_seq, sharing_version FROM cloud_workspaces ORDER BY name, id")?;
        let rows = st.query_map([], |r| Ok(OpenWorkspace {
            id: r.get(0)?, name: r.get(1)?, role: r.get(2)?, member_id: r.get(3)?, opened_at: r.get(4)?, last_seq: r.get(5)?,
            sharing_version: r.get(6)?,
        }))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    })
}

/// The workspace opens on this computer (again: its name, role and member id are updated, its place in the feed kept).
pub fn open_workspace(db: &Db, w: &OpenWorkspace) -> Result<()> {
    db.write(None, |wr| {
        wr.conn().execute(
            "INSERT INTO cloud_workspaces(id, name, role, member_id, opened_at, last_seq, sharing_version) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, role = excluded.role, member_id = excluded.member_id,
                                           sharing_version = excluded.sharing_version",
            params![w.id, w.name, w.role, w.member_id, w.opened_at, w.last_seq, w.sharing_version])?;
        Ok(())
    })
}

/// What Hersir Cloud says now of an open workspace: its name and your role in it.
pub fn update_workspace(db: &Db, id: &str, name: &str, role: &str, member_id: &str) -> Result<bool> {
    db.write(None, |w| {
        Ok(w.conn().execute(
            "UPDATE cloud_workspaces SET name = ?2, role = ?3, member_id = ?4 WHERE id = ?1 AND (name IS NOT ?2 OR role IS NOT ?3 OR member_id IS NOT ?4)",
            params![id, name, role, member_id])? > 0)
    })
}

/// The workspace closes on this computer. Refused while a project this computer shares is in it: stop sharing first.
pub fn close_workspace(db: &Db, id: &str) -> Result<()> {
    db.write(None, |w| {
        let hosted: Option<String> = w.conn().query_row(
            "SELECT p.key FROM cloud_projects cp JOIN projects p ON p.id = cp.project_id WHERE cp.workspace_id = ?1 AND cp.mode = 'host' ORDER BY p.key LIMIT 1",
            [id], |r| r.get(0)).optional()?;
        if let Some(key) = hosted {
            return Err(Error::Invalid(format!("This computer shares {key} with this workspace. Stop sharing it first.")));
        }
        // HT-139: the workspace's projects open here as copies go with it
        crate::cloud_copy::wipe_in(w, id)?;
        w.conn().execute("DELETE FROM cloud_projects WHERE workspace_id = ?1", [id])?;
        w.conn().execute("DELETE FROM cloud_outbox WHERE workspace_id = ?1 AND sent_at IS NULL", [id])?;
        w.conn().execute("DELETE FROM cloud_workspaces WHERE id = ?1", [id])?;
        Ok(())
    })
}

/// You were removed from the workspace (`member.removed`): it is gone from this computer, with what waited for it, and
/// (HT-139) its projects open here as copies and its members (`cloud_copy::wipe_in`). The projects this computer shared
/// with it stay here as they are, no longer shared. The keys of the copies that went.
pub fn forget_workspace(db: &Db, id: &str) -> Result<Vec<String>> {
    db.write(None, |w| {
        let gone = crate::cloud_copy::wipe_in(w, id)?;
        let hosted: Vec<String> = {
            let mut st = w.conn().prepare("SELECT project_id FROM cloud_projects WHERE workspace_id = ?1 AND mode = 'host'")?;
            st.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<Vec<_>>>()?
        };
        w.conn().execute("DELETE FROM cloud_outbox WHERE workspace_id = ?1", [id])?;
        w.conn().execute("DELETE FROM cloud_projects WHERE workspace_id = ?1", [id])?;
        w.conn().execute("DELETE FROM cloud_workspaces WHERE id = ?1", [id])?;
        // HT-139: its cards still waiting for Hersir Cloud's number get this computer's
        for project_id in hosted {
            crate::tasks::number_unnumbered(w, &project_id)?;
        }
        Ok(gone)
    })
}

/// The newest change of the workspace's feed this computer has seen.
pub fn set_last_seq(db: &Db, id: &str, seq: i64) -> Result<()> {
    db.write(None, |w| {
        w.conn().execute("UPDATE cloud_workspaces SET last_seq = max(last_seq, ?2) WHERE id = ?1", params![id, seq])?;
        Ok(())
    })
}

/// HT-186: the workspace's feed is read on from `seq`, also when that is before the place this computer had (`410 too_old`,
/// after the projects' rows were loaded again).
pub fn restart_feed(db: &Db, id: &str, seq: i64) -> Result<()> {
    db.write(None, |w| {
        w.conn().execute("UPDATE cloud_workspaces SET last_seq = ?2 WHERE id = ?1", params![id, seq])?;
        Ok(())
    })
}

// ---- shared projects ----

/// A project shared with a workspace (`cloud_projects`): `host` on the computer that shared it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedProject {
    pub project_id: String,
    pub workspace_id: String,
    pub mode: String,
}

pub fn shared_projects(db: &Db) -> Result<Vec<SharedProject>> {
    db.read(|c| {
        let mut st = c.prepare("SELECT project_id, workspace_id, mode FROM cloud_projects ORDER BY opened_at, project_id")?;
        let rows = st.query_map([], |r| Ok(SharedProject { project_id: r.get(0)?, workspace_id: r.get(1)?, mode: r.get(2)? }))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    })
}

/// The workspace a project is shared with, if it is.
pub fn shared_with(db: &Db, project_id: &str) -> Result<Option<SharedProject>> {
    Ok(shared_projects(db)?.into_iter().find(|p| p.project_id == project_id))
}

/// What a share sends: the project's key, its rows (`project_rows`) without the ones that look secret, and how many
/// were held back (each is in the outbox, refused with `secret_sentence`).
#[derive(Debug, Clone, PartialEq)]
pub struct ShareStart {
    pub key: String,
    pub rows: BTreeMap<String, Vec<Value>>,
    pub held: usize,
}

/// Marks `project_id` shared from this computer with the open workspace `workspace_id`, and gives what to send, in one
/// transaction: every change after it is captured. A row whose text looks secret isn't in the rows: it waits in the
/// outbox, refused with the secret check's sentence, and the rows that hang on it (a card's comments) wait there with it:
/// Hersir Cloud takes no row whose card it doesn't have. `share_undo` takes it back when Hersir Cloud refuses the share.
///
/// HT-186, as Hersir Cloud takes a share: each card goes with its `version`, which its changes count on from, and with its
/// assignee only when that is a member (`cloud_copy::assignee_up`). A goal that looks secret stops the share, as a project
/// can't go without its own row.
pub fn share_begin(db: &Db, project_id: &str, workspace_id: &str) -> Result<ShareStart> {
    let schema = SharingSchema::load()?;
    db.write(None, |w| {
        let c = w.conn();
        let key: Option<String> = c.query_row("SELECT key FROM projects WHERE id = ?1 AND deleted_at IS NULL", [project_id], |r| r.get(0)).optional()?;
        let Some(key) = key else { return Err(Error::NotFound(format!("project {project_id}"))) };
        let open: bool = c.query_row("SELECT count(*) > 0 FROM cloud_workspaces WHERE id = ?1", [workspace_id], |r| r.get(0))?;
        if !open {
            return Err(Error::Invalid("Open the workspace on this computer first.".into()));
        }
        if let Some(ws) = c.query_row("SELECT workspace_id FROM cloud_projects WHERE project_id = ?1", [project_id], |r| r.get::<_, String>(0)).optional()? {
            let name: String = c.query_row("SELECT name FROM cloud_workspaces WHERE id = ?1", [&ws], |r| r.get(0)).optional()?.unwrap_or(ws);
            return Err(Error::Invalid(format!("{key} is shared with {name} already.")));
        }
        // HT-139: a project without a team of its own uses the first team's columns: named, so they go up with it and a
        // copy has them
        c.execute(&format!("UPDATE projects SET team_id = {} WHERE id = ?1 AND team_id IS NULL", crate::projects::FIRST_TEAM), [project_id])?;
        c.execute("INSERT INTO cloud_projects(project_id, workspace_id, mode, opened_at) VALUES (?1, ?2, 'host', ?3)",
                  params![project_id, workspace_id, ids::now_ms()])?;
        let mut rows = project_rows(c, project_id)?;
        // HT-139: your member actor where a row names you here, so it is the same id on every copy
        for (table, list) in rows.iter_mut() {
            let Some(t) = schema.table(table) else { continue };
            for row in list.iter_mut() {
                let Some(row_id) = row.as_object().map(|m| t.key_columns().iter().map(|k| text_of(m.get(*k))).collect::<Vec<_>>().join(",")) else { continue };
                crate::cloud_copy::to_members_in(w, workspace_id, table, &row_id, row)?;
            }
        }
        let c = w.conn();
        // HT-169: a card's label that is a shared label of the workspace here goes as the shared label
        crate::cloud_copy::to_shared_rows(c, workspace_id, &mut rows)?;
        if rows.get("projects").is_some_and(|l| l.iter().any(cols_look_secret)) {
            return Err(Error::Invalid(secret_sentence("projects").into()));
        }
        // the rows that look secret, then what hangs on them, as deep as it goes: (table, row id) → whose sentence it has
        let row_id_of = |t: &SharedTable, row: &Value| t.key_columns().iter().map(|k| text_of(row.get(*k))).collect::<Vec<_>>().join(",");
        let mut back: BTreeMap<(String, String), &'static str> = BTreeMap::new();
        let mut order: Vec<(String, Value)> = Vec::new();
        loop {
            let before = back.len();
            for (table, list) in rows.iter_mut() {
                let Some(t) = schema.table(table) else { continue };
                let mut kept = Vec::with_capacity(list.len());
                for row in list.drain(..) {
                    let why = if cols_look_secret(&row) { Some(secret_sentence(table)) } else {
                        hangs_on(t, &row).and_then(|(to, id)| back.get(&(to.to_string(), id)).copied())
                    };
                    match why {
                        Some(sentence) => {
                            back.insert((table.clone(), row_id_of(t, &row)), sentence);
                            order.push((table.clone(), row));
                        }
                        None => kept.push(row),
                    }
                }
                *list = kept;
            }
            if back.len() == before {
                break;
            }
        }
        // a card before what hangs on it, so it goes first once it may
        order.sort_by_key(|(table, _)| table != "tasks");
        let held = order.len();
        for (table, row) in order {
            let Some(t) = schema.table(&table) else { continue };
            let row_id = row_id_of(t, &row);
            let sentence = back.get(&(table.clone(), row_id.clone())).copied().unwrap_or_else(|| secret_sentence(&table));
            let refused = json!({ "error": LOOKS_SECRET, "message": sentence }).to_string();
            c.execute("INSERT INTO cloud_outbox(id, workspace_id, project_id, tbl, row_id, op, cols_json, base_version, created_at, refused_json)
                       VALUES (?1, ?2, ?3, ?4, ?5, 'insert', ?6, NULL, ?7, ?8)",
                      params![ids::new_id(), workspace_id, project_id, table, row_id, row.to_string(), ids::now_ms(), refused])?;
        }
        // a card held back has no version there yet
        let held_cards: Vec<&String> = back.keys().filter(|(table, _)| table == "tasks").map(|(_, id)| id).collect();
        without_capture(w, |w| {
            w.conn().execute("UPDATE tasks SET version = 1 WHERE project_id = ?1 AND version < 1", [project_id])?;
            for id in &held_cards {
                w.conn().execute("UPDATE tasks SET version = 0 WHERE id = ?1", [id])?;
            }
            Ok(())
        })?;
        if let Some(cards) = rows.get_mut("tasks") {
            for card in cards.iter_mut() {
                let id = text_of(card.get("id"));
                let version: i64 = c.query_row("SELECT version FROM tasks WHERE id = ?1", [&id], |r| r.get(0))?;
                if let Value::Object(m) = card {
                    m.insert("version".into(), version.into());
                    crate::cloud_copy::assignee_up(c, workspace_id, m)?;
                }
            }
        }
        rows.retain(|_, list| !list.is_empty());
        Ok(ShareStart { key, rows, held })
    })
}

/// The row `row` hangs on: the one its project is found by (a comment's card): (table, row id).
fn hangs_on<'a>(t: &'a SharedTable, row: &Value) -> Option<(&'a str, String)> {
    match t.project_path() {
        Some(ProjectPath::Via { column, table, .. }) => Some((table, text_of(row.get(column)))),
        _ => None,
    }
}

fn text_of(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

/// Hersir Cloud took the share at `seq`: the project's rows are as of it (`cloud_copy::set_loaded`). HT-186: the
/// workspace's feed is seen up to it only when the project is the first of the workspace here; else the others' changes
/// before it are still to come.
pub fn share_done(db: &Db, workspace_id: &str, seq: i64) -> Result<()> {
    db.write(None, |w| {
        let c = w.conn();
        let here: Vec<String> = {
            let mut st = c.prepare("SELECT project_id FROM cloud_projects WHERE workspace_id = ?1")?;
            st.query_map([workspace_id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?
        };
        for p in &here {
            crate::cloud_copy::set_loaded(c, p, seq, false)?;
        }
        if here.len() <= 1 {
            c.execute("UPDATE cloud_workspaces SET last_seq = max(last_seq, ?2) WHERE id = ?1", params![workspace_id, seq])?;
        }
        Ok(())
    })
}

/// The share didn't go (Hersir Cloud refused it, or couldn't be reached): the project isn't shared, and nothing waits
/// for it.
pub fn share_undo(db: &Db, project_id: &str) -> Result<()> {
    unshare(db, project_id)
}

/// The project isn't shared from here any more: what still waits for it goes too, and (HT-139) its cards still waiting
/// for Hersir Cloud's number get this computer's.
pub fn unshare(db: &Db, project_id: &str) -> Result<()> {
    db.write(None, |w| {
        w.conn().execute("DELETE FROM cloud_outbox WHERE project_id = ?1 AND sent_at IS NULL", [project_id])?;
        w.conn().execute("DELETE FROM cloud_projects WHERE project_id = ?1", [project_id])?;
        crate::tasks::number_unnumbered(w, project_id)?;
        Ok(())
    })
}

// ---- the outbox ----

/// A captured change, as `POST /workspaces/{ws}/changes` sends it (its `id`, `tbl`, `row_id`, `op`, `cols`,
/// `base_version`), with where it waits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub seq: i64,
    pub id: String,
    pub workspace_id: String,
    pub project_id: Option<String>,
    pub tbl: String,
    pub row_id: String,
    pub op: String,
    pub cols: Option<Value>,
    pub base_version: Option<i64>,
    pub created_at: i64,
}

/// Why a change wasn't taken: Hersir Cloud's error and message, or the secret check's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refusal {
    pub error: String,
    pub message: String,
}

/// A change that hasn't gone, as the window lists it (`OutboxItem`): what it is, when it was made, and why it was
/// refused (None while it waits). HT-171: the refusal's code (`version`, `deleted`, `role`, `looks_secret` …), its
/// workspace, and the card it is of (a card's, a comment's, a run's), so the screens tell it where it happened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutboxItem {
    pub id: String,
    pub what: String,
    pub at: i64,
    pub refused: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub workspace_id: String,
    #[serde(default)]
    pub task_id: Option<String>,
    /// The table and row it changes (`comments` and the comment's id).
    #[serde(default)]
    pub tbl: String,
    #[serde(default)]
    pub row_id: String,
    /// What you wrote in it, to copy when it can't go (a comment's text, a description, acceptance criteria or a title).
    #[serde(default)]
    pub text: Option<String>,
}

const CHANGE_COLS: &str = "seq, id, workspace_id, project_id, tbl, row_id, op, cols_json, base_version, created_at";

fn change_row(r: &rusqlite::Row) -> rusqlite::Result<Change> {
    let cols: Option<String> = r.get(7)?;
    Ok(Change {
        seq: r.get(0)?, id: r.get(1)?, workspace_id: r.get(2)?, project_id: r.get(3)?, tbl: r.get(4)?, row_id: r.get(5)?,
        op: r.get(6)?, cols: cols.and_then(|c| serde_json::from_str(&c).ok()), base_version: r.get(8)?, created_at: r.get(9)?,
    })
}

/// The workspaces with changes waiting (not sent, not refused), of the workspaces open here.
pub fn workspaces_waiting(db: &Db) -> Result<Vec<String>> {
    db.read(|c| {
        let mut st = c.prepare("SELECT DISTINCT o.workspace_id FROM cloud_outbox o JOIN cloud_workspaces w ON w.id = o.workspace_id
                                WHERE o.sent_at IS NULL AND o.refused_json IS NULL ORDER BY o.workspace_id")?;
        Ok(st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<Vec<String>>>()?)
    })
}

/// The changes waiting for `workspace_id` (not sent, not refused), oldest first, at most `limit`.
pub fn waiting(db: &Db, workspace_id: &str, limit: usize) -> Result<Vec<Change>> {
    db.read(|c| {
        let mut st = c.prepare(&format!("SELECT {CHANGE_COLS} FROM cloud_outbox WHERE workspace_id = ?1 AND sent_at IS NULL
                                         AND refused_json IS NULL ORDER BY seq LIMIT ?2"))?;
        Ok(st.query_map(params![workspace_id, limit as i64], change_row)?.collect::<rusqlite::Result<Vec<_>>>()?)
    })
}

/// The long texts a card's change writes (`LONG_TEXTS`); none for any other row.
fn long_texts(ch: &Change) -> Vec<&'static str> {
    if ch.tbl != "tasks" {
        return Vec::new();
    }
    LONG_TEXTS.into_iter().filter(|f| ch.cols.as_ref().is_some_and(|c| c.get(*f).is_some())).collect()
}

/// HT-186: the changes about to go as Hersir Cloud checks them: a change of a card's long text says the version of the card
/// it was based on, every other one none. A text this computer wrote, and Hersir Cloud took, since is based on that
/// (`took` keeps the version it gave on the sent change), so your second edit isn't refused for your first. A card's second
/// long text of the page waits for the answer to the first: the page ends before it.
pub fn set_bases(db: &Db, changes: &mut Vec<Change>) -> Result<()> {
    let mut cards = std::collections::BTreeSet::new();
    if let Some(n) = changes.iter().position(|ch| !long_texts(ch).is_empty() && !cards.insert(ch.row_id.clone())) {
        changes.truncate(n);
    }
    db.read(|c| {
        let mut st = c.prepare("SELECT cols_json, base_version FROM cloud_outbox WHERE workspace_id = ?1 AND tbl = 'tasks' AND row_id = ?2
                                AND sent_at IS NOT NULL AND base_version IS NOT NULL")?;
        for ch in changes.iter_mut() {
            let texts = long_texts(ch);
            if texts.is_empty() || ch.op != "update" {
                ch.base_version = None;
                continue;
            }
            let mut own = vec![0; texts.len()];
            let went = st.query_map(params![ch.workspace_id, ch.row_id], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, i64>(1)?)))?;
            for row in went {
                let (cols, version) = row?;
                let cols: Value = cols.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or(Value::Null);
                for (i, f) in texts.iter().enumerate() {
                    if cols.get(*f).is_some() {
                        own[i] = version.max(own[i]);
                    }
                }
            }
            let own = own.into_iter().min().unwrap_or(0);
            ch.base_version = ch.base_version.map(|b| b.max(own));
        }
        Ok(())
    })
}

/// HT-186: Hersir Cloud takes no change of a row it doesn't have, nor a row that hangs on one. So while a row's insert is
/// held back or refused here: a later change of the row goes into that insert, which is tried again with the row as it is
/// now, once it holds no secret; a delete takes both away; and a new row that hangs on it (a comment on that card) waits
/// with it, with the same reason. How many changes left the queue.
pub fn settle_held(db: &Db, workspace_id: &str) -> Result<usize> {
    let any: bool = db.read(|c| Ok(c.query_row(
        "SELECT EXISTS (SELECT 1 FROM cloud_outbox WHERE workspace_id = ?1 AND op = 'insert' AND sent_at IS NULL AND refused_json IS NOT NULL)",
        [workspace_id], |r| r.get(0))?))?;
    if !any {
        return Ok(0);
    }
    let schema = SharingSchema::load()?;
    let waits = waiting(db, workspace_id, i64::MAX as usize)?;
    db.write(None, |w| {
        let c = w.conn();
        let held = |tbl: &str, row_id: &str, before: i64| -> Result<Option<(String, String)>> {
            Ok(c.query_row("SELECT id, refused_json FROM cloud_outbox WHERE workspace_id = ?1 AND tbl = ?2 AND row_id = ?3 AND op = 'insert'
                            AND sent_at IS NULL AND refused_json IS NOT NULL AND seq < ?4 ORDER BY seq DESC LIMIT 1",
                           params![workspace_id, tbl, row_id, before], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
        };
        let mut settled = 0;
        let mut again: Vec<String> = Vec::new();
        for ch in &waits {
            if ch.op == "insert" {
                let on = schema.table(&ch.tbl).zip(ch.cols.as_ref()).and_then(|(t, cols)| hangs_on(t, cols));
                if let Some((to, id)) = on
                    && let Some((_, why)) = held(to, &id, ch.seq)?
                {
                    c.execute("UPDATE cloud_outbox SET refused_json = ?2 WHERE id = ?1", params![ch.id, why])?;
                    settled += 1;
                }
                continue;
            }
            let Some((insert, _)) = held(&ch.tbl, &ch.row_id, ch.seq)? else { continue };
            c.execute("DELETE FROM cloud_outbox WHERE id = ?1", [&ch.id])?;
            settled += 1;
            if ch.op == "delete" {
                c.execute("DELETE FROM cloud_outbox WHERE id = ?1", [&insert])?;
                again.retain(|id| id != &insert);
            } else if !again.contains(&insert) {
                again.push(insert);
            }
        }
        for id in &again {
            retry_in(w, &schema, id, true)?;
        }
        Ok(settled)
    })
}

/// Hersir Cloud took these changes.
pub fn sent(db: &Db, ids: &[String], at: i64) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    db.write(None, |w| {
        let mut st = w.conn().prepare("UPDATE cloud_outbox SET sent_at = ?2, refused_json = NULL WHERE id = ?1")?;
        for id in ids {
            st.execute(params![id, at])?;
        }
        Ok(())
    })
}

/// The change `id` was refused: it stays in the outbox with its reason until it is tried again or dropped.
pub fn refuse(db: &Db, id: &str, refusal: &Refusal) -> Result<()> {
    db.write(None, |w| {
        w.conn().execute("UPDATE cloud_outbox SET refused_json = ?2 WHERE id = ?1 AND sent_at IS NULL",
                         params![id, serde_json::to_string(refusal)?])?;
        Ok(())
    })
}

/// Drops sent changes older than `before`.
pub fn prune_sent(db: &Db, before: i64) -> Result<usize> {
    db.write(None, |w| Ok(w.conn().execute("DELETE FROM cloud_outbox WHERE sent_at IS NOT NULL AND sent_at < ?1", [before])?))
}

/// What hasn't gone, oldest first: changes waiting and refused ones, each with what it is and why it was refused.
pub fn outbox(db: &Db) -> Result<Vec<OutboxItem>> {
    db.read(|c| {
        let mut st = c.prepare(&format!("SELECT {CHANGE_COLS}, refused_json FROM cloud_outbox WHERE sent_at IS NULL ORDER BY seq"))?;
        let rows: Vec<(Change, Option<String>)> = st.query_map([], |r| Ok((change_row(r)?, r.get(10)?)))?.collect::<rusqlite::Result<_>>()?;
        let mut out = Vec::with_capacity(rows.len());
        for (ch, refused) in rows {
            let refusal = refused.and_then(|j| serde_json::from_str::<Refusal>(&j).ok());
            let task_id = task_of(c, &ch)?;
            out.push(OutboxItem {
                what: what(c, &ch)?, at: ch.created_at, refused: refusal.as_ref().map(|r| r.message.clone()), error: refusal.map(|r| r.error),
                workspace_id: ch.workspace_id.clone(), task_id, tbl: ch.tbl.clone(), row_id: ch.row_id.clone(), text: written_in(&ch), id: ch.id,
            });
        }
        Ok(out)
    })
}

/// HT-142: a card's description or acceptance criteria that Hersir Cloud refused because someone changed it meanwhile
/// (`409 version`, research 3.3): the refused change, which field, your text, and the refusal's sentence ("Ana Ruiz
/// changed this while you wrote. Yours is kept."). The card here has the server's text again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardConflict {
    pub id: String,
    /// `descriptionMd` or `acceptanceMd`.
    pub field: String,
    pub mine: String,
    pub message: String,
}

/// The oldest refused `409 version` change of the card's long texts that still waits for a choice, or None.
pub fn card_conflict(db: &Db, task_id: &str) -> Result<Option<CardConflict>> {
    db.read(|c| {
        let mut st = c.prepare(
            "SELECT id, cols_json, refused_json FROM cloud_outbox WHERE sent_at IS NULL AND tbl = 'tasks' AND row_id = ?1 \
             AND refused_json IS NOT NULL ORDER BY seq",
        )?;
        let rows: Vec<(String, Option<String>, String)> = st.query_map([task_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (id, cols, refused) in rows {
            let Ok(refusal) = serde_json::from_str::<Refusal>(&refused) else { continue };
            if refusal.error != "version" {
                continue;
            }
            let cols: Value = cols.and_then(|c| serde_json::from_str(&c).ok()).unwrap_or(Value::Null);
            for (col, field) in [("description_md", "descriptionMd"), ("acceptance_md", "acceptanceMd")] {
                if let Some(mine) = cols.get(col).and_then(Value::as_str) {
                    return Ok(Some(CardConflict { id, field: field.into(), mine: mine.to_string(), message: refusal.message }));
                }
            }
        }
        Ok(None)
    })
}

/// HT-171: what you wrote in a change: its comment's text, description, acceptance criteria or title, the first there is.
fn written_in(ch: &Change) -> Option<String> {
    ["body_md", "description_md", "acceptance_md", "title"].iter()
        .find_map(|k| ch.cols.as_ref().and_then(|v| v.get(*k)).and_then(Value::as_str).filter(|s| !s.trim().is_empty()).map(str::to_string))
}

/// HT-171: the card a change is of: a card's own, a comment's or a run summary's card; None for any other row.
fn task_of(c: &Connection, ch: &Change) -> Result<Option<String>> {
    let col = |k: &str| ch.cols.as_ref().and_then(|v| v.get(k)).and_then(Value::as_str).map(str::to_string);
    Ok(match ch.tbl.as_str() {
        "tasks" => Some(ch.row_id.clone()),
        "comments" => c.query_row("SELECT task_id FROM comments WHERE id = ?1", [&ch.row_id], |r| r.get::<_, String>(0)).optional()?
            .or_else(|| col("task_id")),
        "run_summaries" => c.query_row("SELECT task_id FROM run_summaries WHERE run_id = ?1", [&ch.row_id], |r| r.get::<_, String>(0)).optional()?
            .or_else(|| col("task_id")),
        "task_labels" | "task_builds_on" | "batch_cards" => ch.row_id.split(',').next().map(str::to_string),
        _ => None,
    })
}

/// "Changed HT-12 Sign-in page", "Added a comment on HT-12": a change in words, from the rows as they are now.
fn what(c: &Connection, ch: &Change) -> Result<String> {
    let verb = match ch.op.as_str() {
        "insert" => "Added",
        "delete" => "Deleted",
        _ => "Changed",
    };
    let first = ch.row_id.split(',').next().unwrap_or_default();
    let col = |k: &str| ch.cols.as_ref().and_then(|v| v.get(k)).and_then(Value::as_str).map(str::to_string);
    let card = |id: &str| -> Result<String> {
        Ok(c.query_row("SELECT identifier FROM tasks WHERE id = ?1", [id], |r| r.get::<_, String>(0)).optional()?.unwrap_or_else(|| "a card".into()))
    };
    let name_of = |table: &str, id: &str| -> Result<Option<String>> {
        Ok(c.query_row(&format!("SELECT name FROM {} WHERE id = ?1", q(table)), [id], |r| r.get::<_, Option<String>>(0)).optional()?.flatten())
    };
    let noun = match ch.tbl.as_str() {
        "tasks" => {
            let (ident, title): (Option<String>, Option<String>) = c.query_row(
                "SELECT identifier, title FROM tasks WHERE id = ?1", [&ch.row_id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?.unwrap_or((None, None));
            let ident = ident.or_else(|| col("identifier")).unwrap_or_else(|| "a card".into());
            match title.or_else(|| col("title")) {
                Some(t) => format!("{ident} {t}"),
                None => ident,
            }
        }
        "comments" => {
            let task = c.query_row("SELECT task_id FROM comments WHERE id = ?1", [&ch.row_id], |r| r.get::<_, String>(0)).optional()?
                .or_else(|| col("task_id"));
            format!("a comment on {}", match task { Some(t) => card(&t)?, None => "a card".into() })
        }
        "projects" => {
            let key = c.query_row("SELECT key FROM projects WHERE id = ?1", [&ch.row_id], |r| r.get::<_, String>(0)).optional()?;
            format!("the project {}", key.or_else(|| col("key")).unwrap_or_default()).trim_end().to_string()
        }
        "run_summaries" => {
            let task = c.query_row("SELECT task_id FROM run_summaries WHERE run_id = ?1", [&ch.row_id], |r| r.get::<_, String>(0)).optional()?
                .or_else(|| col("task_id"));
            format!("a run of {}", match task { Some(t) => card(&t)?, None => "a card".into() })
        }
        "labels" => format!("the label {}", name_of("labels", &ch.row_id)?.or_else(|| col("name")).unwrap_or_default()).trim_end().to_string(),
        "workflow_states" => format!("the column {}", name_of("workflow_states", &ch.row_id)?.or_else(|| col("name")).unwrap_or_default()).trim_end().to_string(),
        "clients" => format!("the client {}", name_of("clients", &ch.row_id)?.or_else(|| col("name")).unwrap_or_default()).trim_end().to_string(),
        "batches" => format!("the batch {}", name_of("batches", &ch.row_id)?.or_else(|| col("name")).unwrap_or_default()).trim_end().to_string(),
        "task_labels" => format!("a label of {}", card(first)?),
        "task_builds_on" => format!("what {} builds on", card(first)?),
        "batch_cards" => format!("the batch of {}", card(first)?),
        "repos" => "the project's repository".to_string(),
        other => format!("a row of {other}"),
    };
    Ok(format!("{verb} {noun}"))
}

/// Try again: a refused change waits to be sent again. An insert takes the row as it is now (so an edited comment goes
/// as edited); one whose row is gone is dropped. HT-186: once the row holds no secret, what was held back because it hangs
/// on it (a card's comments) goes after it.
pub fn retry(db: &Db, id: &str) -> Result<()> {
    let schema = SharingSchema::load()?;
    db.write(None, |w| retry_in(w, &schema, id, false))
}

/// `retry`, in a write. `clean`: only when the row doesn't look secret now; else its insert stays held back.
fn retry_in(w: &Writer, schema: &SharingSchema, id: &str, clean: bool) -> Result<()> {
    let c = w.conn();
    let ch = c.query_row(&format!("SELECT {CHANGE_COLS} FROM cloud_outbox WHERE id = ?1 AND sent_at IS NULL"), [id], change_row).optional()?;
    let Some(ch) = ch else { return Err(Error::NotFound(format!("outbox item {id}"))) };
    if ch.op == "insert"
        && let Some(t) = schema.table(&ch.tbl)
    {
        let keys = t.key_columns();
        let parts: Vec<&str> = ch.row_id.split(',').collect();
        let cond: Vec<String> = keys.iter().enumerate().map(|(i, k)| format!("r.{} = ?{}", q(k), i + 1)).collect();
        let sql = format!("SELECT {} FROM {} AS r WHERE {}", all_cols_sql(t, "r"), q(&ch.tbl), cond.join(" AND "));
        let now: Option<String> = c.query_row(&sql, rusqlite::params_from_iter(parts.iter()), |r| r.get(0)).optional()?;
        match now {
            Some(cols) => {
                let secret = serde_json::from_str(&cols).is_ok_and(|v: Value| cols_look_secret(&v));
                if secret && clean {
                    return Ok(());
                }
                c.execute("UPDATE cloud_outbox SET cols_json = ?2, refused_json = NULL WHERE id = ?1", params![id, cols])?;
                if !secret {
                    for next in held_with(c, schema, &ch)? {
                        retry_in(w, schema, &next, true)?;
                    }
                }
            }
            // HT-139: a copy's row the server never took went back; it is made here again from the change
            None if ch.cols.as_ref().is_some_and(|cols| crate::cloud_copy::remake(w, &ch.tbl, &ch.row_id, cols).unwrap_or(false)) => {
                w.conn().execute("UPDATE cloud_outbox SET refused_json = NULL WHERE id = ?1", [id])?;
            }
            None => {
                c.execute("DELETE FROM cloud_outbox WHERE id = ?1", [id])?;
            }
        }
        return Ok(());
    }
    c.execute("UPDATE cloud_outbox SET refused_json = NULL WHERE id = ?1", [id])?;
    Ok(())
}

/// The inserts held back in the outbox that hang on the row of `ch` (`hangs_on`), oldest first.
fn held_with(c: &Connection, schema: &SharingSchema, ch: &Change) -> Result<Vec<String>> {
    let mut st = c.prepare(&format!("SELECT {CHANGE_COLS} FROM cloud_outbox WHERE workspace_id = ?1 AND op = 'insert' AND sent_at IS NULL
                                     AND refused_json IS NOT NULL AND id <> ?2 ORDER BY seq"))?;
    let rows: Vec<Change> = st.query_map(params![ch.workspace_id, ch.id], change_row)?.collect::<rusqlite::Result<_>>()?;
    Ok(rows.into_iter().filter(|x| {
        schema.table(&x.tbl).zip(x.cols.as_ref()).and_then(|(t, cols)| hangs_on(t, cols)).is_some_and(|(to, id)| to == ch.tbl && id == ch.row_id)
    }).map(|x| x.id).collect())
}

/// Drop: the change is never sent; the row stays as it is on this computer.
pub fn drop_change(db: &Db, id: &str) -> Result<()> {
    db.write(None, |w| {
        let n = w.conn().execute("DELETE FROM cloud_outbox WHERE id = ?1 AND sent_at IS NULL", [id])?;
        if n == 0 {
            return Err(Error::NotFound(format!("outbox item {id}")));
        }
        Ok(())
    })
}

// ---- run summaries (research 3.2) ----

/// HT-171: a run of a shared card as the team sees it (a `run_summaries` row): the agent, whose member and which computer
/// ran it, its CLI and model, when it started and ended, its status and outcome. A teammate's comes from Hersir Cloud's
/// rows; this computer's own from `touch_run_summary`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunSummary {
    pub run_id: String,
    pub task_id: String,
    pub agent_name: String,
    pub agent_role: Option<String>,
    pub member_id: Option<String>,
    pub computer_name: String,
    pub cli: Option<String>,
    pub model: Option<String>,
    pub started_at: Option<i64>,
    pub ended_at: Option<i64>,
    pub status: String,
    pub outcome: Option<String>,
    pub summary: Option<String>,
    pub branch: Option<String>,
}

/// HT-171: the card's run summaries, newest first.
pub fn run_summaries(db: &Db, task_id: &str) -> Result<Vec<RunSummary>> {
    db.read(|c| {
        let mut st = c.prepare(
            "SELECT run_id, task_id, agent_name, agent_role, member_id, computer_name, cli, model, started_at, ended_at, status, outcome,
                    summary, branch
             FROM run_summaries WHERE task_id = ?1 ORDER BY COALESCE(started_at, 0) DESC, run_id")?;
        Ok(st.query_map([task_id], |r| Ok(RunSummary {
            run_id: r.get(0)?, task_id: r.get(1)?, agent_name: r.get(2)?, agent_role: r.get(3)?, member_id: r.get(4)?, computer_name: r.get(5)?,
            cli: r.get(6)?, model: r.get(7)?, started_at: r.get(8)?, ended_at: r.get(9)?, status: r.get(10)?, outcome: r.get(11)?,
            summary: r.get(12)?, branch: r.get(13)?,
        }))?.collect::<rusqlite::Result<Vec<_>>>()?)
    })
}

/// Keeps the run's `run_summaries` row as the run is now, when its card is in a shared project (shared from here or open
/// here as a copy, HT-139): the
/// agent's name and role, your member id in the workspace, this computer's name, the CLI and model, when it started
/// and ended, its status and outcome, the first `SUMMARY_CHARS` of its summary, its branch, the card's pull request and
/// the run's last commit. A run of any other card, or a chat's, has none.
pub fn touch_run_summary(w: &Writer, run_id: &str) -> Result<()> {
    w.conn().execute(
        "INSERT INTO run_summaries(run_id, task_id, agent_name, agent_role, member_id, computer_name, cli, model, started_at,
                                   ended_at, status, outcome, summary, branch, pr_url, last_commit)
         SELECT r.id, r.task_id, a.name, r.role_key, cw.member_id,
                COALESCE((SELECT name FROM devices WHERE is_self = 1 ORDER BY created_at LIMIT 1), ''),
                r.adapter, r.model, r.started_at, r.ended_at, r.status, r.outcome, substr(r.summary_md, 1, ?2),
                NULLIF(r.branch, ''), t.pr_url, r.head_sha
         FROM runs r JOIN tasks t ON t.id = r.task_id JOIN actors a ON a.id = r.agent_actor_id
              JOIN cloud_projects cp ON cp.project_id = t.project_id
              LEFT JOIN cloud_workspaces cw ON cw.id = cp.workspace_id
         WHERE r.id = ?1
         ON CONFLICT(run_id) DO UPDATE SET agent_name = excluded.agent_name, agent_role = excluded.agent_role,
             member_id = excluded.member_id, computer_name = excluded.computer_name, cli = excluded.cli, model = excluded.model,
             started_at = excluded.started_at, ended_at = excluded.ended_at, status = excluded.status, outcome = excluded.outcome,
             summary = excluded.summary, branch = excluded.branch, pr_url = excluded.pr_url, last_commit = excluded.last_commit",
        params![run_id, SUMMARY_CHARS])?;
    Ok(())
}
