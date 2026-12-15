//! Prepares a copy of the demo data for the UI test of the cards to review (HT-84): a paused Chief with Chat on (agents
//! paused in Settings too, Claude Code pointed at the fake, watching the boards off) and its main chat, and the project Shop
//! (SHOP), linked to https://github.com/demo/shop, with two cards in Review, each with an open pull request and QA's run that
//! passed: SHOP-1 "Checkout: pay with iDEAL" (#88, mergeable, its checks passed) and SHOP-2 "Order mails in Dutch and
//! English" (#91, conflicts with its base). GFW-2 goes back to Testing, so these two are all that waits for you: one block,
//! "Ready for review" with "2 cards". gh is a fake this writes into the data folder (`fake-gh`, saved as gh's path): `gh pr
//! view 88` and `gh pr view 91` answer what GitHub would, `gh pr list` an empty list, anything else fails. Shop's repository
//! is an empty folder there (`shop`), so git can't answer the PR check, which changes nothing. Prints the main chat's id.
//! usage: cargo run -p gizai-core --example prep_review_block -- <data dir> <fake claude>
use gizai_core::{chat, db::Db, ids, model::*, projects, runs, seed::ensure_seed, settings, tasks, team};

/// What `gh pr view <n> --json …` answers for SHOP-1's #88 and SHOP-2's #91.
const FAKE_GH: &str = r#"#!/bin/sh
# HT-84's fake gh for scripts/ui-test.sh: the two pull requests of prep_review_block, nothing else.
if [ "$1 $2" = "pr list" ]; then echo '[]'; exit 0; fi
if [ "$1 $2" = "pr view" ]; then
  case "$3" in
    88) echo '{"number":88,"url":"https://github.com/demo/shop/pull/88","state":"OPEN","isDraft":false,"headRefName":"hersir/shop-1-ideal","baseRefName":"main","additions":214,"deletions":37,"changedFiles":9,"mergeable":"MERGEABLE","mergeStateStatus":"CLEAN","statusCheckRollup":[{"__typename":"CheckRun","name":"test","workflowName":"CI","status":"COMPLETED","conclusion":"SUCCESS"}]}'; exit 0;;
    91) echo '{"number":91,"url":"https://github.com/demo/shop/pull/91","state":"OPEN","isDraft":false,"headRefName":"hersir/shop-2-order-mails","baseRefName":"main","additions":96,"deletions":12,"changedFiles":4,"mergeable":"CONFLICTING","mergeStateStatus":"DIRTY","statusCheckRollup":[{"__typename":"CheckRun","name":"test","workflowName":"CI","status":"COMPLETED","conclusion":"SUCCESS"}]}'; exit 0;;
  esac
fi
echo "fake gh: no answer for $*" >&2
exit 1
"#;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    // the paths saved below (gh's, Shop's repository) are absolute: Hersir runs gh in the repository's folder, where a path
    // relative to the folder scripts/ui-test.sh runs in finds nothing
    let dir = &std::env::current_dir().unwrap().join(&a[1]);
    let fake = &a[2];
    let db = Db::open(&dir.join("gizai.db")).unwrap();
    let s = ensure_seed(&db, "Jeffrey").unwrap();
    let you = s.you_id.clone();
    settings::set(&db, "claude_bin", fake).unwrap();
    settings::set(&db, "agents_paused", &true).unwrap();
    settings::set(&db, "watch_boards", &false).unwrap();
    let gh = dir.join("fake-gh");
    std::fs::write(&gh, FAKE_GH).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    settings::set(&db, "gh_bin", &gh.display().to_string()).unwrap();

    let chief = team::add_agent(&db, &you, &s.team_id,
        AgentInput { name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    team::set_agent_status(&db, &you, &chief, "paused").unwrap();
    let qa = team::add_agent(&db, &you, &s.team_id, AgentInput { name: "QA Agent".into(), role_key: "qa".into(), ..Default::default() }).unwrap();
    team::set_agent_status(&db, &you, &qa, "paused").unwrap();
    let (main, _) = chat::main_thread(&db, &you, &chief).unwrap();
    let say = |role: &str, author: &str, body: &str| {
        chat::add_message(&db, chat::NewMessage { thread_id: main.clone(), role: role.into(), author_id: Some(author.into()),
                                                  body_md: Some(body.into()), ..Default::default() }).unwrap();
    };
    say("user", &you, "What is ready for review in the shop?");
    say("agent", &chief, "SHOP-1 and SHOP-2 are in Review, each with its pull request.");

    let cols = team::get(&db, &s.team_id).unwrap().states;
    let col = |n: &str| cols.iter().find(|x| x.name == n).unwrap().id.clone();
    // only Shop's two cards wait for you
    tasks::move_to(&db, &you, &tasks::id_of(&db, "GFW-2").unwrap(), &col("Testing"), "").unwrap();

    let repo = dir.join("shop");
    std::fs::create_dir_all(&repo).unwrap();
    let shop = projects::create(&db, &you, ProjectInput { name: "Shop".into(), key: "SHOP".into(), color: Some("#5b8def".into()),
        repo_path: Some(repo.display().to_string()), repo_url: Some("https://github.com/demo/shop".into()),
        default_branch: Some("main".into()), ..Default::default() }).unwrap();
    for (title, branch, number) in [("Checkout: pay with iDEAL", "hersir/shop-1-ideal", 88), ("Order mails in Dutch and English", "hersir/shop-2-order-mails", 91)] {
        let id = tasks::create(&db, &you, TaskInput { project_id: shop.clone(), title: title.into(), ..Default::default() }).unwrap();
        tasks::move_to(&db, &you, &id, &col("Review"), "").unwrap();
        db.write(None, |w| {
            w.conn().execute("UPDATE tasks SET pr_url=?2, pr_state='open', branch=?3 WHERE id=?1",
                             rusqlite::params![id, format!("https://github.com/demo/shop/pull/{number}"), branch])?;
            Ok(())
        }).unwrap();
        let r = runs::create(&db, &qa, &id, "qa", &ids::new_id(), "/tmp", "/tmp", branch, "/dev/null").unwrap();
        runs::finish(&db, &r, "succeeded", Some(&Outcome { outcome: "qa_pass".into(), summary: "QA passed.".into(), issues: vec![] }), 0, 0, 0, None).unwrap();
    }
    println!("{main}");
}
