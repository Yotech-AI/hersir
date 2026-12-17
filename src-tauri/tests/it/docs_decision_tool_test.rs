//! Docs: the Chief's record_decision, a numbered decision record on a project's Docs page, after the project's own
//! records in docs/decisions, one replacing an older one. HT-89: a project whose Docs is off, or hides Decisions, keeps the
//! record too (before, it was refused and sent to Memory), and its Docs page shows it once Docs and its Decisions are on.
use std::path::Path;
use std::process::Command;

use gizai_core::model::*;
use gizai_core::{projects, team};
use gizai_lib::docs_server::{route, Reply};
use gizai_lib::tools;
use serde_json::{json, Value};

fn git(dir: &Path, args: &[&str]) {
    let o = Command::new("git").args(["-c", "user.email=t@t", "-c", "user.name=Tess", "-c", "commit.gpgsign=false"]).args(args).current_dir(dir).output().unwrap();
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
}

#[tokio::test]
async fn the_chief_records_decisions_numbered_after_the_projects_own() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let repo = tmp.path().join("kade");
    std::fs::create_dir_all(repo.join("docs/decisions")).unwrap();
    std::fs::write(repo.join("docs/decisions/0007-use-sqlite.md"), "# Use SQLite\n\nStatus: superseded\n").unwrap();
    std::fs::write(repo.join("docs/decisions/README.md"), "# How we decide\n").unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "Decisions"]);
    let kade = projects::create(&st.db, &st.you_id, ProjectInput { name: "Kade".into(), key: "KADE".into(), dev_docs: Some(true),
        repo_path: Some(repo.to_string_lossy().into()), default_branch: Some("main".into()), ..Default::default() }).unwrap();
    projects::create(&st.db, &st.you_id, ProjectInput { name: "Shop".into(), key: "SHOP".into(), ..Default::default() }).unwrap();
    gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let chief = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(), ..Default::default() }).unwrap();
    let call = |args: Value| { let (st, chief) = (&st, &chief); async move { tools::call(st, chief, "record_decision", args).await } };

    let first = call(json!({"project": "KADE", "title": "Use Postgres", "decision": "Postgres, not MySQL.", "context": "JSON queries.",
        "task": "KADE-1", "related_files": ["config/database.php"]})).await.unwrap();
    let d = &first["decision"];
    assert_eq!((d["number"].as_i64(), d["status"].as_str(), d["task"].as_str(), d["decidedBy"].as_str()), (Some(8), Some("accepted"), Some("KADE-1"), Some("Chief")),
               "after the project's own 0007: {first}");
    assert_eq!(first["shows"], "Kade's Docs page, Decisions 0008");
    let second = call(json!({"project": "kade", "title": "Use Postgres 17", "decision": "Postgres 17.", "status": "proposed", "supersedes": 8})).await.unwrap();
    assert_eq!(second["decision"]["number"].as_i64(), Some(9));

    // on the page, one log with the project's own
    let Reply::Ok(_, body) = route(&st, &format!("/p/{kade}/index.json")) else { panic!("the index") };
    let index: Value = serde_json::from_slice(&body).unwrap();
    let log: Vec<(&str, &str)> = index["decisions"].as_array().unwrap().iter().map(|d| (d["number"].as_str().unwrap(), d["status"].as_str().unwrap())).collect();
    assert_eq!(log, [("0009", "proposed"), ("0008", "superseded"), ("0007", "superseded")]);

    // HT-89: a project with Docs off keeps the record all the same, and says where it shows once Docs is on; nothing goes to Memory
    let off = call(json!({"project": "SHOP", "title": "Use Stripe", "decision": "Stripe."})).await.unwrap();
    assert_eq!((off["decision"]["number"].as_i64(), off["decision"]["title"].as_str()), (Some(1), Some("Use Stripe")), "{off}");
    assert_eq!(off["shows"], "Shop's Docs page, Decisions 0001, once Docs and its Decisions are on (Edit project → Docs); kept until then");
    assert!(gizai_core::memory::find(&st.db, "Decisions/Shop").unwrap().is_none() && gizai_core::memory::find(&st.db, "Decisions/SHOP").unwrap().is_none());
    // once Docs is on, Shop's Docs page shows it
    let shop = projects::list(&st.db).unwrap().into_iter().find(|p| p.key == "SHOP").unwrap();
    projects::update(&st.db, &st.you_id, &shop.id, ProjectInput { name: shop.name.clone(), key: shop.key.clone(), dev_docs: Some(true),
        ..Default::default() }).unwrap();
    let Reply::Ok(_, body) = route(&st, &format!("/p/{}/index.json", shop.id)) else { panic!("Shop's index") };
    let index: Value = serde_json::from_slice(&body).unwrap();
    let log: Vec<(&str, &str)> = index["decisions"].as_array().unwrap().iter().map(|d| (d["number"].as_str().unwrap(), d["status"].as_str().unwrap())).collect();
    assert_eq!(log, [("0001", "accepted")], "{index}");
    // a project with Docs on that hides Decisions: the same
    projects::create(&st.db, &st.you_id, ProjectInput { name: "Lab".into(), key: "LAB".into(), dev_docs: Some(true),
        docs_off: Some(vec!["decisions".into()]), ..Default::default() }).unwrap();
    let hidden = call(json!({"project": "LAB", "title": "Use Redis", "decision": "Redis for the queue."})).await.unwrap();
    assert_eq!(hidden["decision"]["number"].as_i64(), Some(1), "{hidden}");
    assert_eq!(hidden["shows"], "Lab's Docs page, Decisions 0001, once Docs and its Decisions are on (Edit project → Docs); kept until then");
    // and KADE's, with Docs and Decisions on, says only where it is, as before
    assert_eq!(first["shows"], "Kade's Docs page, Decisions 0008");
    // a decision needs its title and its text
    assert!(call(json!({"project": "KADE", "title": "No decision"})).await.is_err());
    assert!(call(json!({"project": "KADE", "title": "Rejected", "decision": "No.", "status": "rejected"})).await.is_err());
}
