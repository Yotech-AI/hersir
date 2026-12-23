// HT-136 QA: sharing a project from this computer, on the core's side (`cloud_share`, migration 0034).
// - The share's rows are only the shared project's, only the sharing schema's fields: the folder, the worktree copy
//   (`.env`), install, setup and preview commands never go.
// - The capture: every change of a shared project's rows waits in `cloud_outbox`, in order, with only the listed fields
//   (an update only the ones that changed); another project's rows, a project not shared yet or any more, and a change of
//   a field off the list add nothing. The triggers are TEMP: never in the file.
// - The secret check (3.6): private keys, `sk-ant-` and the other well-known shapes, not ordinary text; a comment with one
//   is held back at the share with 3.6's sentence, word for word.
// - The outbox: waiting, sent, refused with its reason, Try again (the row as it is now), Drop.
// - Run summaries: a run of a shared card keeps its row and it is captured; a run of another project's card has none.
// - Migration 0034: its tables, on the sharing schema's lists.
use std::collections::BTreeSet;

use gizai_core::cloud_share::{self, OpenWorkspace, Refusal};
use gizai_core::db::Db;
use gizai_core::model::*;
use gizai_core::sharing::SharingSchema;
use gizai_core::{comments, projects, runs, seed, tasks, team};
use serde_json::Value;

const WS: &str = "ws-yotech";
/// 3.6's sentence, word for word.
const SENTENCE: &str = "This comment looks like it holds a secret, so Hersir didn't share it. Edit it, or keep it on this computer.";
const PRIVATE_KEY: &str = "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQ\n-----END OPENSSH PRIVATE KEY-----";
/// Put together (`concat!`), so no secret scanner takes this file for a key.
const ANTHROPIC_KEY: &str = concat!("sk-ant", "-api03-Zx8Kq2Lm9Vb4Nc7Hd1Gf6Js3Pw5Rt0Ye8Ua2Io4");

struct S {
    db: Db,
    you: String,
    team: String,
    /// Shared with WS (once `share`d).
    kade: String,
    /// Never shared.
    other: String,
}

fn setup() -> S {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let kade = projects::create(&db, &s.you_id, ProjectInput {
        name: "Kade portal".into(), key: "KADE".into(), repo_path: Some("/home/jefsev/code/kade".into()),
        worktree_copy: Some(vec![".env".into(), ".env.local".into()]), worktree_install: Some(true),
        worktree_setup: Some("cp ../secrets.env .env && npm ci".into()), preview_command: Some("npm run dev -- --port 4400".into()),
        ..Default::default()
    }).unwrap();
    let other = projects::create(&db, &s.you_id, ProjectInput { name: "Other".into(), key: "OTH".into(), ..Default::default() }).unwrap();
    cloud_share::open_workspace(&db, &OpenWorkspace {
        id: WS.into(), name: "Yotech".into(), role: "owner".into(), member_id: "m-you".into(), opened_at: 1, last_seq: 0,
        sharing_version: SharingSchema::load().unwrap().version as i64,
    }).unwrap();
    S { db, you: s.you_id, team: s.team_id, kade, other }
}

impl S {
    fn card(&self, project: &str, title: &str) -> String {
        tasks::create(&self.db, &self.you, TaskInput { project_id: project.into(), title: title.into(), ..Default::default() }).unwrap()
    }
    fn share(&self) -> cloud_share::ShareStart {
        cloud_share::share_begin(&self.db, &self.kade, WS).unwrap()
    }
    /// Every change in the outbox that hasn't gone, oldest first: (tbl, op, row_id, cols).
    fn waiting(&self) -> Vec<(String, String, String, Option<Value>)> {
        cloud_share::waiting(&self.db, WS, 10_000).unwrap().into_iter().map(|c| (c.tbl, c.op, c.row_id, c.cols)).collect()
    }
    fn mark_all_sent(&self) {
        let ids: Vec<String> = cloud_share::waiting(&self.db, WS, 10_000).unwrap().into_iter().map(|c| c.id).collect();
        cloud_share::sent(&self.db, &ids, 1).unwrap();
    }
    fn count(&self, sql: &str) -> i64 {
        self.db.read(|c| Ok(c.query_row(sql, [], |r| r.get(0))?)).unwrap()
    }
}

/// Every key a row or change's columns name must be its table's on the sharing schema.
fn assert_listed(schema: &SharingSchema, tbl: &str, cols: &Value) {
    let t = schema.table(tbl).unwrap_or_else(|| panic!("{tbl} isn't on the schema's shared list"));
    let allowed: BTreeSet<&str> = t.columns().into_iter().collect();
    for k in cols.as_object().unwrap().keys() {
        assert!(allowed.contains(k.as_str()), "{tbl}.{k} isn't on the schema's list");
    }
}

/// None of this computer's own settings of a project, by value.
fn assert_nothing_local(text: &str) {
    for local in ["/home/jefsev/code/kade", ".env", "secrets.env", "npm ci", "npm run dev", "4400"] {
        assert!(!text.contains(local), "{local:?} left in {text}");
    }
}

// ---- the share's rows ----

#[test]
fn a_share_sends_only_the_projects_rows_and_only_the_listed_fields() {
    let s = setup();
    let card = s.card(&s.kade, "Sign-in page");
    comments::add(&s.db, &s.you, &card, "Looks good", None).unwrap();
    let theirs = s.card(&s.other, "Not shared");
    comments::add(&s.db, &s.you, &theirs, "Stays here", None).unwrap();
    let start = s.share();
    assert_eq!((start.key.as_str(), start.held), ("KADE", 0));
    let schema = SharingSchema::load().unwrap();
    for (tbl, rows) in &start.rows {
        for row in rows {
            // a row's version may go beside its fields (HT-186, PROTOCOL.md: "only the schema's fields (and `version`)")
            let mut row = row.clone();
            row.as_object_mut().unwrap().remove("version");
            assert_listed(&schema, tbl, &row);
        }
    }
    // a row's version may go along, which isn't one of its fields (HT-186)
    let text = serde_json::to_string(&start.rows).unwrap();
    assert_nothing_local(&text);
    assert!(!text.contains(&s.other) && !text.contains(&theirs) && !text.contains("Not shared") && !text.contains("Stays here"), "{text}");
    assert_eq!(start.rows["projects"].len(), 1);
    assert_eq!(start.rows["projects"][0]["id"], Value::String(s.kade.clone()));
    assert_eq!(start.rows["tasks"].len(), 1);
    assert_eq!(start.rows["tasks"][0]["title"], "Sign-in page");
    assert_eq!(start.rows["comments"][0]["body_md"], "Looks good");
    assert!(start.rows.keys().all(|t| schema.table(t).is_some()));
    assert_eq!(cloud_share::shared_projects(&s.db).unwrap().len(), 1);
    // a second share of it is refused
    assert!(cloud_share::share_begin(&s.db, &s.kade, WS).is_err());
}

#[test]
fn a_share_needs_the_workspace_open_here() {
    let s = setup();
    let e = cloud_share::share_begin(&s.db, &s.kade, "ws-elsewhere").unwrap_err().to_string();
    assert!(e.contains("Open the workspace on this computer first."), "{e}");
    assert!(cloud_share::shared_projects(&s.db).unwrap().is_empty());
}

// ---- the capture ----

#[test]
fn nothing_is_captured_before_a_share_or_after_it_stops() {
    let s = setup();
    let card = s.card(&s.kade, "Before");
    comments::add(&s.db, &s.you, &card, "before the share", None).unwrap();
    assert_eq!(s.count("SELECT count(*) FROM cloud_outbox"), 0);
    s.share();
    s.card(&s.kade, "During");
    assert!(!s.waiting().is_empty());
    cloud_share::unshare(&s.db, &s.kade).unwrap();
    assert_eq!(s.count("SELECT count(*) FROM cloud_outbox WHERE sent_at IS NULL"), 0, "what waited for it went");
    s.card(&s.kade, "After");
    assert_eq!(s.count("SELECT count(*) FROM cloud_outbox"), 0);
}

#[test]
fn every_change_of_a_shared_project_waits_in_order_and_another_projects_never() {
    let s = setup();
    s.share();
    let card = s.card(&s.kade, "Sign-in page");
    tasks::update(&s.db, &s.you, &card, TaskPatch { title: Some("Sign-in page, round 2".into()), ..Default::default() }).unwrap();
    let comment = comments::add(&s.db, &s.you, &card, "Ready for testing", None).unwrap();
    // another project's card and comment
    let theirs = s.card(&s.other, "Not shared");
    comments::add(&s.db, &s.you, &theirs, "Stays here", None).unwrap();
    tasks::update(&s.db, &s.you, &theirs, TaskPatch { title: Some("Still not shared".into()), ..Default::default() }).unwrap();

    let schema = SharingSchema::load().unwrap();
    let w = s.waiting();
    let text = serde_json::to_string(&w).unwrap();
    assert!(!text.contains(&theirs) && !text.contains("Not shared") && !text.contains("Stays here"), "{text}");
    for (tbl, _, _, cols) in &w {
        if let Some(c) = cols {
            assert_listed(&schema, tbl, c);
        }
    }
    // in order: the card added, its title changed (only the title), the comment added
    let card_insert = w.iter().position(|(t, op, id, _)| t == "tasks" && op == "insert" && *id == card).expect("the card's insert");
    let title = w.iter().position(|(t, op, id, _)| t == "tasks" && op == "update" && *id == card).expect("the title's update");
    let added = w.iter().position(|(t, op, id, _)| t == "comments" && op == "insert" && *id == comment).expect("the comment's insert");
    assert!(card_insert < title && title < added, "{w:?}");
    let title_cols = w[title].3.as_ref().unwrap().as_object().unwrap();
    assert_eq!(title_cols.get("title"), Some(&Value::String("Sign-in page, round 2".into())));
    assert!(!title_cols.contains_key("description_md") && !title_cols.contains_key("project_id"), "an update sends what changed: {title_cols:?}");
    // the outbox's seq is the order they go in
    let seqs: Vec<i64> = cloud_share::waiting(&s.db, WS, 100).unwrap().iter().map(|c| c.seq).collect();
    assert!(seqs.windows(2).all(|p| p[0] < p[1]));
}

#[test]
fn the_projects_folder_worktree_and_preview_commands_never_go() {
    let s = setup();
    s.share();
    s.mark_all_sent();
    projects::update(&s.db, &s.you, &s.kade, ProjectInput {
        name: "Kade portal".into(), key: "KADE".into(), repo_path: Some("/home/jefsev/code/kade-2".into()),
        worktree_copy: Some(vec![".env.production".into()]), worktree_install: Some(false),
        worktree_setup: Some("npm ci && cp ../prod.env .env".into()), preview_command: Some("npm run dev -- --port 4401".into()),
        ..Default::default()
    }).unwrap();
    let w = s.waiting();
    let text = serde_json::to_string(&w).unwrap();
    for local in ["kade-2", ".env", "prod.env", "npm ci", "npm run dev", "4401"] {
        assert!(!text.contains(local), "{local:?} was captured: {text}");
    }
    // a change of a listed field does go
    projects::update(&s.db, &s.you, &s.kade, ProjectInput { name: "Kade portal".into(), key: "KADE".into(), goal_md: Some("Ship it".into()),
        ..Default::default() }).unwrap();
    let w = s.waiting();
    assert!(w.iter().any(|(t, op, _, c)| t == "projects" && op == "update" && c.as_ref().is_some_and(|c| c["goal_md"] == "Ship it")), "{w:?}");
}

#[test]
fn the_capture_triggers_are_temp_and_never_in_the_file() {
    let s = setup();
    assert_eq!(s.count("SELECT count(*) FROM sqlite_master WHERE type = 'trigger' AND name LIKE 'cloud_capture_%'"), 0);
    // on the writer's connection
    let temp: i64 = s.db.write(None, |w| Ok(w.conn().query_row(
        "SELECT count(*) FROM sqlite_temp_master WHERE type = 'trigger' AND name LIKE 'cloud_capture_%'", [], |r| r.get(0))?)).unwrap();
    let shared = SharingSchema::load().unwrap().shared.len() as i64;
    assert!(temp >= 2 * shared, "an insert and a delete trigger per shared table at least: {temp}");
}

#[test]
fn without_capture_a_write_isnt_sent() {
    let s = setup();
    s.share();
    s.mark_all_sent();
    s.db.write(None, |w| cloud_share::without_capture(w, |w| {
        w.conn().execute("UPDATE projects SET goal_md = 'from Hersir Cloud' WHERE id = ?1", [&s.kade])?;
        Ok(())
    })).unwrap();
    assert!(s.waiting().is_empty());
    // and capture is on again after it
    projects::update(&s.db, &s.you, &s.kade, ProjectInput { name: "Kade portal".into(), key: "KADE".into(), goal_md: Some("mine".into()),
        ..Default::default() }).unwrap();
    // (the update without a repository also removes the repos row: that is captured too)
    let projects: Vec<_> = s.waiting().into_iter().filter(|w| w.0 == "projects").collect();
    assert_eq!(projects.len(), 1, "{projects:?}");
    assert_eq!(projects[0].3.as_ref().unwrap()["goal_md"], "mine");
}

// ---- the secret check (3.6) ----

#[test]
fn the_secret_check_finds_well_known_secret_shapes() {
    // the key-shaped ones are put together here, so no secret scanner takes this file for one
    let made = |prefix: &str, rest: &str| format!("{prefix}{rest}");
    for secret in [
        PRIVATE_KEY.to_string(),
        "-----BEGIN RSA PRIVATE KEY-----\nMIIEow\n-----END RSA PRIVATE KEY-----".to_string(),
        ANTHROPIC_KEY.to_string(),
        format!("Use this one: {ANTHROPIC_KEY} for now"),
        made("ghp", "_Zx8Kq2Lm9Vb4Nc7Hd1Gf6Js3Pw5Rt0Ye8Ua2I"),
        made("AKIA", "QAQAQAQA7TESTONL"),
        made("sk_li", "ve_Qq8Zx2Lm9Vb4Nc7Hd1Gf6Jt"),
        // HT-186: every shape Hersir Cloud refuses, so none leaves this computer to be refused there
        made("rk_te", "st_Qq8Zx2Lm9Vb4Nc7Hd1Gf6Jt"),
        made("sk-pr", "oj-Zx8Kq2Lm9Vb4Nc7Hd1Gf6"),
        made("glp", "at-Zx8Kq2Lm9Vb4Nc7Hd1Gf6"),
        made("np", "m_Zx8Kq2Lm9Vb4Nc7Hd1Gf6Js3Pw5Rt0Ye8Ua2"),
        made("AI", "zaZx8Kq2Lm9Vb4Nc7Hd1Gf6Js3Pw5Rt0Ye8Ua"),
        made("xox", "b-1234567890-Zx8Kq2Lm9Vb4"),
        made("AS", "IAQAQAQAQA7TESTONL"),
        "ANTHROPIC_API_KEY=Zx8Kq2Lm9Vb4Nc7Hd1Gf6Js3Pw5".to_string(),
        "export DATABASE_PASSWORD=\"x9Kq2Lm8Vb4Nc7Hd1Gf6Js3P\"".to_string(),
    ] {
        assert!(cloud_share::looks_secret(&secret), "{secret:?} should look secret");
    }
}

#[test]
fn the_secret_check_leaves_ordinary_text_alone() {
    for text in [
        "Looks good, ready for testing.",
        "See /home/jefsev/code/kade/src/pages/SignIn.tsx line 42",
        "Commit 1de1782a9f3c4b2e8d7f6a5b4c3d2e1f0a9b8c7d is on main",
        "Card id 123e4567-e89b-12d3-a456-426614174000",
        "NODE_ENV=production",
        // HT-186: as Hersir Cloud, a `.env` line with a commit, a branch or a link isn't one
        "COMMIT=1de1782a9f3c4b2e8d7f6a5b4c3d2e1f0a9b8c7d",
        "BRANCH=hersir/ht-186-teams-follows-the-real-hersir-cloud",
        "APP_URL=https://app.hersir.dev/w/0197a3c2/plan",
        "The task-description-for-the-sign-in-page",
        "sk-ant-",
        "Ask the risk-assessment team about it",
    ] {
        assert!(!cloud_share::looks_secret(text), "{text:?} shouldn't look secret");
    }
}

#[test]
fn a_comment_with_a_secret_is_held_back_at_the_share_with_the_sentence_of_3_6() {
    let s = setup();
    let card = s.card(&s.kade, "Deploy");
    let key_comment = comments::add(&s.db, &s.you, &card, &format!("The key: {ANTHROPIC_KEY}"), None).unwrap();
    let pk_comment = comments::add(&s.db, &s.you, &card, PRIVATE_KEY, None).unwrap();
    let fine = comments::add(&s.db, &s.you, &card, "Deployed", None).unwrap();
    assert_eq!(cloud_share::secret_sentence("comments"), SENTENCE);
    let start = s.share();
    assert_eq!(start.held, 2);
    let text = serde_json::to_string(&start.rows).unwrap();
    assert!(!text.contains("sk-ant-") && !text.contains("PRIVATE KEY"), "{text}");
    assert!(text.contains(&fine));
    let items = cloud_share::outbox(&s.db).unwrap();
    let refused: Vec<_> = items.iter().filter(|i| i.refused.is_some()).collect();
    assert_eq!(refused.len(), 2, "{items:?}");
    for i in &refused {
        assert_eq!(i.refused.as_deref(), Some(SENTENCE));
        assert_eq!(i.what, "Added a comment on KADE-1");
    }
    // held back: never among what waits to be sent
    let ids: Vec<String> = s.waiting().into_iter().map(|w| w.2).collect();
    assert!(!ids.contains(&key_comment) && !ids.contains(&pk_comment));
}

// ---- the outbox ----

#[test]
fn a_refused_change_stays_in_the_outbox_with_its_reason_until_try_again_or_drop() {
    let s = setup();
    s.share();
    s.mark_all_sent();
    let card = s.card(&s.kade, "Sign-in page");
    let changes = cloud_share::waiting(&s.db, WS, 100).unwrap();
    let insert = changes.iter().find(|c| c.tbl == "tasks" && c.row_id == card).unwrap().clone();
    cloud_share::refuse(&s.db, &insert.id, &Refusal { error: "version".into(), message: "Someone changed this while you wrote. Yours is kept.".into() }).unwrap();
    let items = cloud_share::outbox(&s.db).unwrap();
    let it = items.iter().find(|i| i.id == insert.id).unwrap();
    assert_eq!(it.refused.as_deref(), Some("Someone changed this while you wrote. Yours is kept."));
    // HT-139: a card made in a shared project, on the sharing computer too, has no number until Hersir Cloud's
    assert_eq!(it.what, "Added KADE-? Sign-in page");
    assert!(cloud_share::waiting(&s.db, WS, 100).unwrap().iter().all(|c| c.id != insert.id), "a refused change doesn't go again by itself");
    // Try again takes the row as it is now
    s.db.write(None, |w| cloud_share::without_capture(w, |w| {
        w.conn().execute("UPDATE tasks SET title = 'Sign-in page, edited' WHERE id = ?1", [&card])?;
        Ok(())
    })).unwrap();
    cloud_share::retry(&s.db, &insert.id).unwrap();
    let again = cloud_share::waiting(&s.db, WS, 100).unwrap().into_iter().find(|c| c.id == insert.id).expect("waits again");
    assert_eq!(again.cols.unwrap()["title"], "Sign-in page, edited");
    assert!(cloud_share::outbox(&s.db).unwrap().iter().find(|i| i.id == insert.id).unwrap().refused.is_none());
    // Drop: never sent
    cloud_share::refuse(&s.db, &insert.id, &Refusal { error: "role".into(), message: "Your role in Yotech can't do this.".into() }).unwrap();
    cloud_share::drop_change(&s.db, &insert.id).unwrap();
    assert!(cloud_share::outbox(&s.db).unwrap().iter().all(|i| i.id != insert.id));
    assert!(cloud_share::drop_change(&s.db, &insert.id).is_err());
}

#[test]
fn sent_changes_leave_the_outbox() {
    let s = setup();
    s.share();
    s.card(&s.kade, "One");
    assert!(!cloud_share::outbox(&s.db).unwrap().is_empty());
    s.mark_all_sent();
    assert!(cloud_share::outbox(&s.db).unwrap().is_empty());
    assert!(cloud_share::workspaces_waiting(&s.db).unwrap().is_empty());
}

#[test]
fn a_workspace_with_a_shared_project_doesnt_close_here() {
    let s = setup();
    s.share();
    let e = cloud_share::close_workspace(&s.db, WS).unwrap_err().to_string();
    assert!(e.contains("This computer shares KADE with this workspace. Stop sharing it first."), "{e}");
    cloud_share::unshare(&s.db, &s.kade).unwrap();
    cloud_share::close_workspace(&s.db, WS).unwrap();
    assert!(cloud_share::open_workspaces(&s.db).unwrap().is_empty());
}

// ---- run summaries (3.2) ----

#[test]
fn a_run_of_a_shared_card_keeps_its_summary_and_it_is_captured() {
    let s = setup();
    let agent = team::add_agent(&s.db, &s.you, &s.team, AgentInput { name: "Backend".into(), role_key: "backend".into(), ..Default::default() }).unwrap();
    s.share();
    let card = s.card(&s.kade, "Sign-in page");
    let theirs = s.card(&s.other, "Not shared");
    let run = runs::create(&s.db, &agent, &card, "backend", "sess-1", "/home/jefsev/code/kade", "/wt/kade-1", "kade-1", "/logs/run.log").unwrap();
    let other_run = runs::create(&s.db, &agent, &theirs, "backend", "sess-2", "/x", "/wt/oth-1", "oth-1", "/logs/oth.log").unwrap();
    runs::set_running(&s.db, &run, 4242).unwrap();
    runs::set_running(&s.db, &other_run, 4243).unwrap();
    runs::set_head_sha(&s.db, &run, "abc1234").unwrap();
    let long = "x".repeat(5000);
    runs::finish(&s.db, &run, "succeeded", Some(&Outcome { outcome: "ready_for_testing".into(), summary: long, issues: vec![] }), 0, 0, 0, None).unwrap();
    runs::finish(&s.db, &other_run, "succeeded", None, 0, 0, 0, None).unwrap();

    let (task, status, commit, len, member): (String, String, Option<String>, i64, Option<String>) = s.db.read(|c| Ok(c.query_row(
        "SELECT task_id, status, last_commit, length(summary), member_id FROM run_summaries WHERE run_id = ?1", [&run],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?)).unwrap();
    assert_eq!((task.as_str(), status.as_str(), commit.as_deref(), member.as_deref()), (card.as_str(), "succeeded", Some("abc1234"), Some("m-you")));
    assert_eq!(len, cloud_share::SUMMARY_CHARS, "a short summary");
    assert_eq!(s.count("SELECT count(*) FROM run_summaries"), 1, "another project's run has none");
    let w = s.waiting();
    let schema = SharingSchema::load().unwrap();
    let sums: Vec<_> = w.iter().filter(|(t, _, id, _)| t == "run_summaries" && *id == run).collect();
    assert!(!sums.is_empty(), "{w:?}");
    for (_, _, _, c) in &sums {
        let c = c.as_ref().unwrap();
        assert_listed(&schema, "run_summaries", c);
        let text = c.to_string();
        assert!(!text.contains("/logs/") && !text.contains("sess-1") && !text.contains("/wt/"), "no log, session or worktree: {text}");
    }
}

// ---- migration 0034 ----

#[test]
fn migration_0034_makes_the_teams_tables_and_they_are_on_the_schemas_lists() {
    let s = setup();
    let schema = SharingSchema::load().unwrap();
    for t in ["cloud_workspaces", "cloud_projects", "cloud_members", "cloud_outbox", "cloud_audit_heads"] {
        assert_eq!(s.count(&format!("SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = '{t}'")), 1, "{t}");
        assert!(schema.local.contains_key(t), "{t} is local");
        assert!(schema.table(t).is_none(), "{t} is never shared");
        assert!(gizai_core::scope::THIS_COMPUTER_TABLES.contains(&t), "{t} is kept across a restore");
    }
    assert_eq!(s.count("SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'run_summaries'"), 1);
    assert!(schema.table("run_summaries").is_some(), "run_summaries is shared");
    let last = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/migrations")).unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string()).max().unwrap();
    assert_eq!(last, "0035_project_website.sql", "HT-155's 0035 after it");
    assert_eq!(gizai_core::db::SCHEMA_VERSION, 35);
}
