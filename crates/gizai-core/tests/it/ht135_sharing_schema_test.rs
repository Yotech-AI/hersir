//! HT-135: the sharing schema (`crates/gizai-core/sharing-schema.json`), the contract Hersir Cloud (HC-c) copies and
//! HT-c part 2 makes its triggers from. These tests pin the card's four checks:
//! (a) every table and column of the database at `SCHEMA_VERSION` is on exactly one of `shared` and `local`, and a
//!     column on neither or on both is named;
//! (b) no field that research 3.2 keeps on the computer is on `shared`;
//! (c) the file's SHA-256 equals `sharing-schema.sha256`, and `version` moves with it;
//! (d) the file has the contract's shape, every role is one of the four, and no `write` list has `viewer`.

use std::collections::BTreeSet;

use gizai_core::db::{Db, SCHEMA_VERSION};
use gizai_core::sharing::{self, Op, ProjectPath, Role, SharingSchema};
use serde_json::Value;

/// Each version of the file with its SHA-256. A change to the file raises `version`, writes the new hash in
/// `sharing-schema.sha256` and adds its line here; Hersir Cloud pins the same pair.
const VERSIONS: &[(u32, &str)] = &[
    (1, "1c59775a061851121d35b1ceb00cc9f6239522eb7d4b957c3cfaea7a1d807560"),
    (2, "10dd160b70c208692db5914b6989fc0cf1657d72fb77bb9c215f9b0370c561a4"),
    // HT-155: projects.website_url, site_json and site_icon on projects' local list
    (3, "ab19f3b47c98c9598e4bdd4263477182f31d235ab947d4eb96d6d10fce21d83b"),
];

fn problems_of(db: &Db, schema: &SharingSchema) -> Vec<String> {
    db.read(|c| schema.database_problems(c)).unwrap()
}

fn on_disk(name: &str) -> Vec<u8> {
    std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(name)).unwrap()
}

// (a) ---------------------------------------------------------------------------------------------------------------

#[test]
fn every_table_and_column_of_the_database_is_on_exactly_one_list() {
    let db = Db::open_in_memory().unwrap();
    let version: i64 = db.read(|c| Ok(c.query_row("PRAGMA user_version", [], |r| r.get(0))?)).unwrap();
    assert_eq!(version, SCHEMA_VERSION, "the database is at SCHEMA_VERSION");
    let problems = problems_of(&db, &SharingSchema::load().unwrap());
    assert!(problems.is_empty(), "sharing-schema.json and the database differ:\n{}", problems.join("\n"));
}

#[test]
fn every_table_of_the_database_is_on_a_list_even_one_with_no_column_shared() {
    // Not only that each column is listed: each table the database has appears under shared or local by name.
    let db = Db::open_in_memory().unwrap();
    let schema = SharingSchema::load().unwrap();
    let tables: Vec<String> = db
        .read(|c| {
            let mut st = c.prepare(
                "SELECT name FROM pragma_table_list WHERE schema='main' AND type IN ('table','virtual') AND name NOT LIKE 'sqlite_%'",
            )?;
            let rows = st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            Ok(rows)
        })
        .unwrap();
    assert!(tables.len() > 40, "the database has its tables: {tables:?}");
    for t in &tables {
        assert!(schema.shared.contains_key(t) || schema.local.contains_key(t), "{t} is on neither list");
    }
}

#[test]
fn a_new_column_on_neither_list_fails_and_the_message_names_it() {
    let db = Db::open_in_memory().unwrap();
    db.write(None, |w| {
        w.conn().execute("ALTER TABLE tasks ADD COLUMN secret_x TEXT", [])?;
        Ok(())
    })
    .unwrap();
    let problems = problems_of(&db, &SharingSchema::load().unwrap());
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("tasks.secret_x") && problems[0].contains("neither"), "{}", problems[0]);
}

#[test]
fn a_new_table_fails_and_each_of_its_columns_is_named() {
    let db = Db::open_in_memory().unwrap();
    db.write(None, |w| {
        w.conn().execute("CREATE TABLE cloud_things (id TEXT PRIMARY KEY, token TEXT)", [])?;
        Ok(())
    })
    .unwrap();
    let problems = problems_of(&db, &SharingSchema::load().unwrap());
    for col in ["cloud_things.id", "cloud_things.token"] {
        assert!(problems.iter().any(|p| p.contains(col) && p.contains("neither")), "{col} not named in {problems:?}");
    }
}

#[test]
fn a_column_on_both_lists_fails_and_the_message_names_it() {
    let db = Db::open_in_memory().unwrap();
    let mut schema = SharingSchema::load().unwrap();
    schema.local.get_mut("tasks").unwrap().push("title".into());
    let problems = problems_of(&db, &schema);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("tasks.title") && problems[0].contains("both"), "{}", problems[0]);
    assert!(schema.is_shared("tasks", "title") && schema.is_local("tasks", "title"));
}

#[test]
fn a_column_dropped_from_both_lists_fails_and_is_named() {
    let db = Db::open_in_memory().unwrap();
    let mut schema = SharingSchema::load().unwrap();
    schema.local.get_mut("workflow_states").unwrap().retain(|c| c != "auto");
    let problems = problems_of(&db, &schema);
    assert!(problems.iter().any(|p| p.contains("workflow_states.auto") && p.contains("neither")), "{problems:?}");
}

#[test]
fn a_listed_column_the_database_does_not_have_is_named() {
    let db = Db::open_in_memory().unwrap();
    let mut schema = SharingSchema::load().unwrap();
    schema.local.get_mut("projects").unwrap().push("gone_column".into());
    schema.local.insert("gone_table".into(), vec!["id".into()]);
    let problems = problems_of(&db, &schema);
    assert!(problems.iter().any(|p| p.contains("projects.gone_column")), "{problems:?}");
    assert!(problems.iter().any(|p| p.contains("gone_table")), "{problems:?}");
}

#[test]
fn no_table_may_be_named_before_a_migration_makes_it() {
    assert!(sharing::TABLES_TO_COME.is_empty(), "{:?}", sharing::TABLES_TO_COME);
    let db = Db::open_in_memory().unwrap();
    let has: i64 = db
        .read(|c| Ok(c.query_row("SELECT count(*) FROM sqlite_master WHERE type='table' AND name='run_summaries'", [], |r| r.get(0))?))
        .unwrap();
    assert_eq!(has, 1, "HT-136's 0034 makes run_summaries");
    // A shared table that isn't to come and isn't in the database is a problem.
    let mut schema = SharingSchema::load().unwrap();
    let t = schema.shared.remove("run_summaries").unwrap();
    schema.shared.insert("run_notes".into(), t);
    let problems = problems_of(&db, &schema);
    assert!(problems.iter().any(|p| p.contains("run_notes")), "{problems:?}");
}

// (b) ---------------------------------------------------------------------------------------------------------------

/// The fields research 3.2 (and 3.6, item 3) keeps on the computer, with the database's names for them.
const NEVER_SHARED: &[(&str, &[&str])] = &[
    (
        "projects",
        &[
            "folder_path",
            "worktree_copy_json", // copies files such as `.env` into worktrees
            "worktree_install",
            "worktree_setup",
            "preview_command",
            "preview_start_secs",
            "lead_may_merge",
            "budget_amount_minor",
            "budget_currency",
            "budget_hours",
            "hourly_rate_minor",
            "runs_on_json",
            "dev_docs",
            "screenshots_json",
        ],
    ),
    (
        "clients",
        &[
            "legal_name",
            "vat_number",
            "coc_number",
            "iban",
            "email",
            "phone",
            "website",
            "street",
            "postal_code",
            "city",
            "country",
            "vat_rate_bp",
            "payment_terms_days",
            "notes_md",
        ],
    ),
    ("orgs", &["legal_name", "vat_number", "coc_number", "default_vat_rate_bp"]),
    ("workflow_states", &["auto"]),
    ("repos", &["local_path"]),
    ("tasks", &["logged_hours", "runs_on_json", "claimed_by_run_id", "lease_expires_at"]),
    ("agent_configs", &["instructions_md", "permission_mode", "default_cwd", "mcp_extra_json", "allowed_tools_json", "folders_json"]),
    ("api_tokens", &["token_sha256"]),
];

/// Tables that hold nothing a shared project sends: no column of theirs is shared.
const NEVER_SHARED_TABLES: &[&str] = &[
    "column_agents",
    "contacts",
    "runs",
    "run_refusals",
    "chat_threads",
    "chat_messages",
    "chat_queue",
    "chat_cards",
    "chat_search",
    "pending_actions",
    "docs",
    "doc_versions",
    "docs_baselines",
    "docs_changes",
    "docs_decisions",
    "files",
    "artifacts",
    "artifact_versions",
    "agent_configs",
    "api_tokens",
    "settings",
    "devices",
    "changes",
    "remote_devices",
    "remote_hosts",
    "remote_log",
    "approvals",
];

/// What (b) checks: each field 3.2 keeps here that `schema` shares.
fn shared_local_fields(schema: &SharingSchema) -> Vec<String> {
    let mut out = Vec::new();
    for (table, cols) in NEVER_SHARED {
        for c in *cols {
            if schema.is_shared(table, c) {
                out.push(format!("{table}.{c}"));
            }
        }
    }
    for table in NEVER_SHARED_TABLES {
        if schema.shared.contains_key(*table) {
            out.push((*table).to_string());
        }
    }
    // Column names that say what they hold: a path, a command, a secret, money.
    for (table, t) in &schema.shared {
        for c in t.columns() {
            let bad = ["path", "folder", "worktree", "preview", "setup", "install", "token", "secret", "iban", "budget", "rate", "env", "cwd", "log"];
            if bad.iter().any(|b| c.split('_').any(|part| part == *b)) {
                out.push(format!("{table}.{c}"));
            }
        }
    }
    out
}

#[test]
fn no_field_that_3_2_keeps_on_the_computer_is_shared() {
    let schema = SharingSchema::load().unwrap();
    let shared = shared_local_fields(&schema);
    assert!(shared.is_empty(), "sharing-schema.json shares what never leaves the computer: {shared:?}");
    // And each is on local, so the database check (a) can't have missed one.
    for (table, cols) in NEVER_SHARED {
        for c in *cols {
            assert!(schema.is_local(table, c), "{table}.{c} is on local");
        }
    }
}

#[test]
fn the_check_names_a_local_field_put_on_shared() {
    let mut schema = SharingSchema::load().unwrap();
    schema.shared.get_mut("projects").unwrap().fields.push("folder_path".into());
    schema.shared.get_mut("clients").unwrap().fields.push("iban".into());
    schema.shared.get_mut("projects").unwrap().fields.push("worktree_setup".into());
    schema.shared.insert("contacts".into(), schema.shared["clients"].clone());
    let shared = shared_local_fields(&schema);
    for name in ["projects.folder_path", "clients.iban", "projects.worktree_setup", "contacts"] {
        assert!(shared.iter().any(|s| s == name), "{name} not named in {shared:?}");
    }
}

// (c) ---------------------------------------------------------------------------------------------------------------

#[test]
fn the_files_sha256_is_the_pinned_one() {
    let pinned = on_disk("sharing-schema.sha256");
    let pinned = String::from_utf8(pinned).unwrap();
    assert!(pinned.ends_with('\n') && !pinned.contains('\r'), "one line with an LF: {pinned:?}");
    let line = pinned.strip_suffix('\n').unwrap();
    assert!(!line.contains('\n'), "one line: {pinned:?}");
    assert_eq!(line.len(), 64);
    assert!(line.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)), "lower-case hex: {line}");
    assert_eq!(sharing::pinned_sha256(), line);

    let file = on_disk("sharing-schema.json");
    assert_eq!(file, sharing::FILE.as_bytes(), "FILE is the file, byte for byte");
    assert_eq!(sharing::sha256_hex(&file), line, "sharing-schema.json changed: raise its version and write its new SHA-256");
    assert_eq!(sharing::file_sha256(), sharing::pinned_sha256());
}

#[test]
fn the_file_is_utf8_with_lf_line_ends() {
    let file = on_disk("sharing-schema.json");
    let text = std::str::from_utf8(&file).expect("UTF-8");
    assert!(!text.contains('\r'), "LF line ends only");
    assert!(!text.starts_with('\u{feff}'), "no byte order mark");
    assert!(text.ends_with('\n'));
}

#[test]
fn a_change_to_the_file_without_a_raised_version_fails() {
    let schema = SharingSchema::load().unwrap();
    let hash = sharing::file_sha256();
    let known = VERSIONS.iter().find(|(v, _)| *v == schema.version);
    match known {
        None => panic!(
            "sharing-schema.json is at version {} with SHA-256 {hash}: add the pair to VERSIONS, as Hersir Cloud pins it",
            schema.version
        ),
        Some((v, h)) => assert_eq!(
            *h, hash,
            "sharing-schema.json changed but its version is still {v}: raise version, and pin the new SHA-256"
        ),
    }
    assert_eq!(schema.version, VERSIONS.iter().map(|(v, _)| *v).max().unwrap(), "the newest version is the file's");
    let versions: BTreeSet<_> = VERSIONS.iter().map(|(v, _)| v).collect();
    let hashes: BTreeSet<_> = VERSIONS.iter().map(|(_, h)| h).collect();
    assert_eq!(versions.len(), VERSIONS.len(), "each version once");
    assert_eq!(hashes.len(), VERSIONS.len(), "a new version has a new hash");
}

#[test]
fn the_hash_differs_after_any_change_to_the_text() {
    // A one-byte change (a field added, the version alone raised) gives another hash.
    let raised = sharing::FILE.replacen("\"version\": 3", "\"version\": 4", 1);
    assert_ne!(raised, sharing::FILE);
    assert_ne!(sharing::sha256_hex(raised.as_bytes()), sharing::pinned_sha256());
    assert_eq!(SharingSchema::parse(&raised).unwrap().version, 4);
}

// (d) ---------------------------------------------------------------------------------------------------------------

#[test]
fn the_file_has_the_contracts_shape_and_version_3() {
    let v: Value = serde_json::from_str(sharing::FILE).unwrap();
    let keys = |v: &Value| v.as_object().unwrap().keys().cloned().collect::<BTreeSet<_>>();
    assert_eq!(keys(&v), ["local", "shared", "version"].map(String::from).into());
    assert_eq!(v["version"], 3);
    for (table, t) in v["shared"].as_object().unwrap() {
        assert_eq!(keys(t), ["fields", "key", "project", "write"].map(String::from).into(), "shared.{table}");
        assert!(t["key"].is_string() && t["project"].is_string(), "shared.{table}");
        assert!(t["fields"].as_array().unwrap().iter().all(Value::is_string), "shared.{table}.fields");
        assert_eq!(keys(&t["write"]), ["delete", "insert", "update"].map(String::from).into(), "shared.{table}.write");
        for op in ["insert", "update", "delete"] {
            for role in t["write"][op].as_array().unwrap() {
                let role = role.as_str().unwrap();
                assert!(["owner", "admin", "member", "viewer"].contains(&role), "shared.{table}.write.{op}: {role}");
                assert_ne!(role, "viewer", "shared.{table}.write.{op}: a viewer never writes");
            }
        }
    }
    for (table, cols) in v["local"].as_object().unwrap() {
        assert!(cols.as_array().unwrap().iter().all(Value::is_string), "local.{table}");
    }
    let schema = SharingSchema::load().unwrap();
    assert_eq!(schema.version, 3);
}

#[test]
fn no_role_may_write_as_a_viewer_and_the_owner_writes_every_table() {
    let schema = SharingSchema::load().unwrap();
    for (table, t) in &schema.shared {
        for op in [Op::Insert, Op::Update, Op::Delete] {
            assert!(!t.may(Role::Viewer, op), "{table}: viewer may {op:?}");
            assert!(!t.writers(op).contains(&Role::Viewer));
            assert!(t.may(Role::Owner, op), "{table}: owner may {op:?}");
            assert!(t.may(Role::Admin, op), "{table}: admin may {op:?}");
        }
        for op in [Op::Insert, Op::Update] {
            assert!(t.may(Role::Member, op), "{table}: member may {op:?} (research 3.4)");
        }
    }
}

#[test]
fn parse_refuses_what_the_contract_does_not_allow_and_names_it() {
    let base: Value = serde_json::from_str(sharing::FILE).unwrap();
    let with = |f: &dyn Fn(&mut Value)| {
        let mut v = base.clone();
        f(&mut v);
        SharingSchema::parse(&v.to_string())
    };
    let err = |f: &dyn Fn(&mut Value)| with(f).unwrap_err().to_string();

    assert!(with(&|_| {}).is_ok());
    let e = err(&|v| v["shared"]["tasks"]["write"]["update"].as_array_mut().unwrap().push("viewer".into()));
    assert!(e.contains("shared.tasks.write.update") && e.contains("viewer"), "{e}");
    let e = err(&|v| v["shared"]["comments"]["write"]["insert"] = serde_json::json!(["guest"]));
    assert!(e.contains("guest"), "{e}");
    let e = err(&|v| v["shared"]["tasks"]["secret"] = true.into());
    assert!(e.contains("secret"), "{e}");
    let e = err(&|v| v["extra"] = 1.into());
    assert!(e.contains("extra"), "{e}");
    let e = err(&|v| {
        v["shared"]["labels"].as_object_mut().unwrap().remove("write");
    });
    assert!(e.contains("write"), "{e}");
    let e = err(&|v| v["shared"]["tasks"]["write"].as_object_mut().unwrap().remove("delete").map(|_| ()).unwrap());
    assert!(e.contains("delete"), "{e}");
    let e = err(&|v| v["version"] = 0.into());
    assert!(e.contains("version"), "{e}");
    let e = err(&|v| v["shared"]["tasks"]["fields"].as_array_mut().unwrap().push("title".into()));
    assert!(e.contains("tasks.title") && e.contains("twice"), "{e}");
    let e = err(&|v| v["local"]["runs"].as_array_mut().unwrap().push("pid".into()));
    assert!(e.contains("runs.pid") && e.contains("twice"), "{e}");
    let e = err(&|v| v["shared"]["comments"]["project"] = "task_id→nowhere.project_id".into());
    assert!(e.contains("nowhere"), "{e}");
    let e = err(&|v| v["shared"]["comments"]["project"] = "task id".into());
    assert!(e.contains("shared.comments.project"), "{e}");
    assert!(SharingSchema::parse("not json").is_err());
}

// What 3.1 and 3.2 send ---------------------------------------------------------------------------------------------

#[test]
fn shared_holds_what_3_1_and_3_2_send() {
    let schema = SharingSchema::load().unwrap();
    let want: &[(&str, &[&str])] = &[
        // the project's own row: name, key, colour, status, goal; client's name; the repository's link and main branch
        ("projects", &["id", "name", "key", "color", "status", "goal_md"]),
        ("clients", &["name"]),
        ("repos", &["remote_url", "default_branch"]),
        // its columns: name, category, order, next column, WIP limit
        ("workflow_states", &["name", "category", "sort_key", "next_state_id", "wip_limit"]),
        // cards
        (
            "tasks",
            &[
                "identifier",
                "title",
                "description_md",
                "acceptance_md",
                "state_id",
                "sort_key",
                "priority",
                "assignee_actor_id",
                "owner_person_id",
                "due_on",
                "estimate_hours",
                "hold",
                "hold_reason",
                "branch",
                "pr_url",
            ],
        ),
        ("comments", &["task_id", "body_md"]),
        ("labels", &["name"]),
        ("task_labels", &["task_id", "label_id"]),
        ("task_builds_on", &["task_id", "builds_on_id"]),
        ("batches", &["project_id", "name"]),
        ("batch_cards", &["task_id", "batch_id"]),
        // what a card's run shows the team (3.2)
        (
            "run_summaries",
            &[
                "agent_name",
                "agent_role",
                "member_id",
                "computer_name",
                "cli",
                "model",
                "started_at",
                "ended_at",
                "status",
                "outcome",
                "summary",
                "branch",
                "pr_url",
                "last_commit",
            ],
        ),
    ];
    for (table, cols) in want {
        assert!(schema.table(table).is_some(), "{table} is shared");
        for c in *cols {
            assert!(schema.is_shared(table, c), "{table}.{c} is shared");
        }
    }
    let tables: BTreeSet<&str> = schema.shared.keys().map(String::as_str).collect();
    let wanted: BTreeSet<&str> = want.iter().map(|(t, _)| *t).collect();
    assert_eq!(tables, wanted, "shared holds exactly these tables");
}

#[test]
fn local_holds_the_rows_3_2_names() {
    let schema = SharingSchema::load().unwrap();
    for t in ["column_agents", "runs", "chat_threads", "chat_messages", "docs", "files", "contacts", "remote_devices", "remote_hosts"] {
        assert!(schema.local.contains_key(t), "{t} is on local");
    }
    for (t, c) in [("workflow_states", "auto"), ("projects", "folder_path"), ("projects", "worktree_copy_json"), ("projects", "preview_command")] {
        assert!(schema.is_local(t, c) && !schema.is_shared(t, c), "{t}.{c} is local");
    }
}

#[test]
fn each_shared_tables_project_resolves() {
    let schema = SharingSchema::load().unwrap();
    for (table, t) in &schema.shared {
        let path = t.project_path().unwrap_or_else(|| panic!("{table}.project {:?} reads", t.project));
        match path {
            ProjectPath::Column(c) => assert!(t.columns().contains(&c), "{table}.{c}"),
            ProjectPath::Via { column, table: to, target } | ProjectPath::Back { column, table: to, target } => {
                assert!(t.columns().contains(&column), "{table}.{column}");
                assert!(schema.is_shared(to, target), "{table}.project ends at {to}.{target}, which is shared");
            }
        }
    }
    let tl = schema.table("task_labels").unwrap();
    assert_eq!(tl.key_columns(), ["task_id", "label_id"]);
    assert_eq!(
        schema.table("comments").unwrap().project_path(),
        Some(ProjectPath::Via { column: "task_id", table: "tasks", target: "project_id" })
    );
    assert_eq!(
        schema.table("workflow_states").unwrap().project_path(),
        Some(ProjectPath::Back { column: "team_id", table: "projects", target: "team_id" })
    );
    assert_eq!(schema.table("projects").unwrap().project_path(), Some(ProjectPath::Column("id")));
}

#[test]
fn reading_the_schema_adds_no_trigger_and_changes_no_row() {
    let db = Db::open_in_memory().unwrap();
    let count = |sql: &str| -> i64 { db.read(|c| Ok(c.query_row(sql, [], |r| r.get(0))?)).unwrap() };
    let triggers = count("SELECT count(*) FROM sqlite_master WHERE type='trigger'");
    let changes = count("SELECT count(*) FROM changes");
    let schema = SharingSchema::load().unwrap();
    let _ = problems_of(&db, &schema);
    assert_eq!(count("SELECT count(*) FROM sqlite_master WHERE type='trigger'"), triggers);
    assert_eq!(count("SELECT count(*) FROM changes"), changes);
    assert_eq!(count("SELECT count(*) FROM sqlite_master WHERE type='table' AND name LIKE 'cloud_%'"), 5, "HT-136's 0034 makes the five cloud tables");
}
