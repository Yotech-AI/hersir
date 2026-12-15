//! HT-30 QA: show_progress, the Chief's read tool for how far a project is (`src-tauri/src/tools/progress.rs`), whose result
//! the chat shows as the progress block under the answer (Figma frame 27).
//! - It is in the catalog as a read tool that takes the project.
//! - Its columns on Hersir's own data, with frame 27's numbers (Done 9, Review 1, Testing 2, In progress 3, To do 3,
//!   Backlog 6): furthest along first, each column once, cancelled, archived and deleted cards and other projects' cards
//!   left out, so the columns add up to `open` plus `done` (the card's first criterion). By key, name or id; an unknown
//!   project says so.
//! - Today's tokens ("3.4M tokens today") and the cards QA sent back today: runs on its cards only, today (UTC) only, a
//!   deleted run left out, a card sent back twice counted once.
//! - What waits for you: its cards on hold, its cards in Review (HT-83: every one unless another person reviews it), and
//!   what the Chief asks about its cards.
//! - Runs on its cards (a fake Claude Code that takes one step and waits): working with the agent, role, newest step
//!   ("Edit: src/checkout/Shipping.tsx") and minutes, the CLI, model and effort; only QA running: testing; nine running:
//!   eight listed, the longest running first, `running_count` 9, long titles and steps cut, and the whole result under the
//!   4000 characters a chat keeps of a tool's result, so the block gets whole JSON.
//! - End to end with the fake Claude Code: the Chief's prompt says to call show_progress when asked how far a project is;
//!   the call needs no OK; the chat keeps its result with the answer, `at` the moment it was taken; a later change to the
//!   board leaves that answer's numbers as they were, and a new call has the new ones (the card's second criterion, on the
//!   backend's side: the window's "then" is in src/components/chat/ProgressBlock.test.tsx).
use gizai_core::model::*;
use gizai_core::{ids, projects, tasks, team};
use gizai_lib::{AppState, tools};
use serde_json::{Value, json};

const DAY: i64 = 24 * 60 * 60 * 1000;

struct T {
    st: AppState,
    lead: String,
    team_id: String,
    _dir: tempfile::TempDir,
}

fn setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(dir.path());
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let lead = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    T { st, lead, team_id, _dir: dir }
}

impl T {
    fn project(&self, name: &str, key: &str) -> String {
        projects::create(&self.st.db, &self.st.you_id, ProjectInput { name: name.into(), key: key.into(), ..Default::default() }).unwrap()
    }
    /// The id of the board's column of `category`.
    fn column(&self, category: &str) -> String {
        team::get(&self.st.db, &self.team_id).unwrap().states.into_iter().find(|s| s.category == category)
            .unwrap_or_else(|| panic!("no {category} column")).id
    }
    /// `n` cards of `project` in the column of `category`: their ids.
    fn cards(&self, project: &str, category: &str, n: usize) -> Vec<String> {
        let state = self.column(category);
        (0..n).map(|i| tasks::create(&self.st.db, &self.st.you_id, TaskInput { project_id: project.into(), title: format!("{category} {i}"),
            state_id: Some(state.clone()), ..Default::default() }).unwrap()).collect()
    }
    async fn progress(&self, project: &str) -> Value {
        tools::call(&self.st, &self.lead, "show_progress", json!({"project": project})).await
            .unwrap_or_else(|e| panic!("show_progress failed: {e}"))
    }
    /// A finished run of the Team Lead's on `task` (None: a chat turn), written straight to the database.
    #[allow(clippy::too_many_arguments)]
    fn run(&self, task: Option<&str>, outcome: Option<&str>, started: i64, ended: i64, input: i64, output: i64, deleted: bool) {
        let id = ids::new_id();
        self.st.db.write(None, |w| {
            w.conn().execute(
                "INSERT INTO runs (id, created_at, updated_at, deleted_at, org_id, agent_actor_id, task_id, trigger, role_key, outcome, adapter,
                                   status, log_path, started_at, ended_at, input_tokens, output_tokens)
                 VALUES (?1, ?2, ?3, ?4, (SELECT id FROM orgs LIMIT 1), ?5, ?6, ?7, 'qa', ?8, 'claude_code', 'succeeded', '/tmp/run.jsonl',
                         ?2, ?3, ?9, ?10)",
                rusqlite::params![id, started, ended, deleted.then_some(ended), self.lead, task, if task.is_some() { "routed" } else { "chat" },
                                  outcome, input, output])?;
            Ok(())
        }).unwrap();
    }
}

/// The result's columns as (name, category, cards).
fn columns(v: &Value) -> Vec<(String, String, i64)> {
    v["columns"].as_array().expect("columns").iter()
        .map(|c| (c["name"].as_str().unwrap().to_string(), c["category"].as_str().unwrap().to_string(), c["cards"].as_i64().unwrap())).collect()
}

fn want(cols: &[(&str, &str, i64)]) -> Vec<(String, String, i64)> {
    cols.iter().map(|(n, c, k)| (n.to_string(), c.to_string(), *k)).collect()
}

#[test]
fn show_progress_is_a_read_tool_that_takes_the_project() {
    let cat = tools::catalog();
    let t = cat.iter().find(|t| t.name == "show_progress").expect("show_progress is in the catalog");
    assert!(t.read_only, "it only reads: the Chief calls it without an OK");
    assert_eq!(t.input_schema["required"], json!(["project"]));
    assert!(t.input_schema["properties"]["project"].is_object(), "{}", t.input_schema);
    assert!(t.description.contains("Use it when the user asks how far a project is"), "{}", t.description);
    assert!(t.description.contains("don't repeat its numbers"), "{}", t.description);
}

#[tokio::test]
async fn the_columns_add_up_to_the_projects_open_and_done_cards_furthest_along_first() {
    let t = setup();
    let web = t.project("shop-web", "SHOP");
    let other = t.project("shop-api", "API");
    // frame 27's numbers, made in the board's order backwards so the result's order comes from the columns, not the cards
    for (category, n) in [("done", 9), ("review", 1), ("testing", 2), ("in_progress", 3), ("ready", 3), ("backlog", 6)] {
        t.cards(&web, category, n);
    }
    // left out: a cancelled card, one archived from Done, a deleted one, and another project's cards
    let done = t.column("done");
    let cancelled = team::add_state(&t.st.db, &t.st.you_id, &t.team_id, "Cancelled", &done, "cancelled").unwrap();
    tasks::create(&t.st.db, &t.st.you_id, TaskInput { project_id: web.clone(), title: "Dropped".into(), state_id: Some(cancelled), ..Default::default() }).unwrap();
    let archived = t.cards(&web, "done", 1).remove(0);
    tasks::archive(&t.st.db, &t.st.you_id, &archived).unwrap();
    let deleted = t.cards(&web, "ready", 1).remove(0);
    t.st.db.write(None, |w| { w.conn().execute("UPDATE tasks SET deleted_at = 1 WHERE id = ?1", [&deleted])?; Ok(()) }).unwrap();
    t.cards(&other, "review", 4);

    let before = ids::now_ms();
    let v = t.progress("SHOP").await;
    assert_eq!(columns(&v), want(&[("Done", "done", 9), ("Review", "review", 1), ("Testing", "testing", 2), ("In progress", "in_progress", 3),
        ("To do", "ready", 3), ("Backlog", "backlog", 6)]), "{v}");
    let strip: i64 = columns(&v).iter().map(|c| c.2).sum();
    assert_eq!((v["open"].as_i64(), v["done"].as_i64(), strip), (Some(15), Some(9), 24), "the strip's parts add up to open and done");
    assert_eq!(v["project"], json!({"id": web, "key": "SHOP", "name": "shop-web", "color": null}));
    let at = v["at"].as_i64().expect("at: when it was taken");
    assert!(at >= before && at <= ids::now_ms(), "{at}");
    // nothing runs; its one card in Review waits for you (HT-83: every card in Review does, unless another person reviews it)
    assert_eq!((v["state"].as_str(), &v["minutes"], &v["cli"], &v["model"], &v["effort"]), (Some("idle"), &Value::Null, &Value::Null, &Value::Null, &Value::Null));
    assert_eq!((v["running"].clone(), v["running_count"].as_i64()), (json!([]), Some(0)));
    assert_eq!((v["tokens_today"].as_i64(), v["sent_back_today"].as_i64(), v["waiting"].as_i64()), (Some(0), Some(0), Some(1)));

    // a card in Deploy comes between Done and Review; it is open
    t.cards(&web, "deploy", 1);
    let v = t.progress("SHOP").await;
    assert_eq!(columns(&v).iter().map(|c| c.0.as_str()).collect::<Vec<_>>(), ["Done", "Deploy", "Review", "Testing", "In progress", "To do", "Backlog"]);
    assert_eq!((v["open"].as_i64(), v["done"].as_i64()), (Some(16), Some(9)));

    // the same project by its name, its key in lower case and its id; the other project has only its own cards
    for name in ["shop-web", "shop", web.as_str()] {
        assert_eq!(t.progress(name).await["project"]["id"], json!(web), "{name}");
    }
    let api = t.progress("API").await;
    assert_eq!((columns(&api), api["open"].as_i64(), api["done"].as_i64()), (want(&[("Review", "review", 4)]), Some(4), Some(0)));
    // a project without cards: no columns
    t.project("blog", "BLOG");
    let blog = t.progress("BLOG").await;
    assert_eq!((blog["columns"].clone(), blog["open"].as_i64(), blog["done"].as_i64()), (json!([]), Some(0), Some(0)));
    // one Hersir doesn't know
    let e = tools::call(&t.st, &t.lead, "show_progress", json!({"project": "nowhere"})).await.expect_err("no such project");
    assert!(e.to_lowercase().contains("project"), "{e}");
    let e = tools::call(&t.st, &t.lead, "show_progress", json!({})).await.expect_err("the project is required");
    assert!(e.contains("project"), "{e}");
}

#[tokio::test]
async fn todays_tokens_and_the_cards_qa_sent_back_today_count_this_projects_cards_today_only() {
    let t = setup();
    let web = t.project("shop-web", "SHOP");
    let other = t.project("shop-api", "API");
    let c = t.cards(&web, "in_progress", 6);
    let elsewhere = t.cards(&other, "in_progress", 1).remove(0);
    let now = ids::now_ms();
    let today = now - now.rem_euclid(DAY);
    let yesterday = today - 60 * 60 * 1000;
    // card 0: sent back twice today (one card), 1.4M tokens
    t.run(Some(&c[0]), Some("qa_fail"), today, today, 1_000_000, 400_000, false);
    t.run(Some(&c[0]), Some("qa_fail"), today, now, 0, 0, false);
    // card 1: sent back today, 2.0M tokens
    t.run(Some(&c[1]), Some("qa_fail"), today, now, 1_800_000, 200_000, false);
    // card 2: sent back yesterday, its tokens yesterday
    t.run(Some(&c[2]), Some("qa_fail"), yesterday, yesterday, 5_000_000, 0, false);
    // card 3: a run that started yesterday and sent it back today: its tokens are yesterday's
    t.run(Some(&c[3]), Some("qa_fail"), yesterday, today, 700_000, 0, false);
    // card 4: a deleted run; card 5: QA passed it
    t.run(Some(&c[4]), Some("qa_fail"), today, now, 9_000_000, 0, true);
    t.run(Some(&c[5]), Some("qa_pass"), today, now, 0, 0, false);
    // another project's card, and a chat turn: not this project's
    t.run(Some(&elsewhere), Some("qa_fail"), today, now, 7_000_000, 0, false);
    t.run(None, None, today, now, 3_000_000, 0, false);

    let v = t.progress("shop-web").await;
    assert_eq!(v["tokens_today"].as_i64(), Some(3_400_000), "3.4M tokens today: {v}");
    assert_eq!(v["sent_back_today"].as_i64(), Some(3), "cards 0, 1 and 3, each once: {v}");
    let api = t.progress("shop-api").await;
    assert_eq!((api["tokens_today"].as_i64(), api["sent_back_today"].as_i64()), (Some(7_000_000), Some(1)));
}

#[tokio::test]
async fn what_waits_for_you_is_its_cards_on_hold_every_card_in_review_another_person_doesnt_review_and_what_the_chief_asks_about_them() {
    let t = setup();
    let web = t.project("shop-web", "SHOP");
    let other = t.project("shop-api", "API");
    let held = t.cards(&web, "in_progress", 1).remove(0);
    tasks::update(&t.st.db, &t.st.you_id, &held, TaskPatch { hold: Some("blocked".into()), hold_reason: Some("Which carrier?".into()), ..Default::default() }).unwrap();
    // HT-83: three cards in Review wait for you: two assigned to you and one to no one; one another person reviews doesn't
    let review = t.column("review");
    for title in ["Shipping", "Coupons"] {
        tasks::create(&t.st.db, &t.st.you_id, TaskInput { project_id: web.clone(), title: title.into(), state_id: Some(review.clone()),
            assignee_id: Some(t.st.you_id.clone()), ..Default::default() }).unwrap();
    }
    t.cards(&web, "review", 1);
    let anna = gizai_core::users::create(&t.st.db, &t.st.you_id, "Anna", None).unwrap();
    tasks::create(&t.st.db, &t.st.you_id, TaskInput { project_id: web.clone(), title: "Anna reviews this".into(), state_id: Some(review.clone()),
        assignee_id: Some(anna), ..Default::default() }).unwrap();
    // the Chief asks about one of its cards
    let asked = t.cards(&web, "ready", 1).remove(0);
    crate::main_chat::asks(&t.st, &t.lead, "Which payment provider?", "question", std::slice::from_ref(&asked), "Mollie or Stripe? I recommend Mollie.");
    // another project's card on hold, and the Chief's question about it, wait for you there
    let theirs = t.cards(&other, "in_progress", 1).remove(0);
    tasks::update(&t.st.db, &t.st.you_id, &theirs, TaskPatch { hold: Some("blocked".into()), hold_reason: Some("Which API?".into()), ..Default::default() }).unwrap();
    crate::main_chat::asks(&t.st, &t.lead, "REST or GraphQL?", "question", std::slice::from_ref(&theirs), "REST or GraphQL?");

    assert_eq!(t.progress("SHOP").await["waiting"].as_i64(), Some(5), "1 on hold, 3 in Review, 1 question");
    assert_eq!(t.progress("API").await["waiting"].as_i64(), Some(2));
}

// ---- runs on its cards: a fake Claude Code that takes one step and waits until it is stopped ----

#[cfg(unix)]
mod running {
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::time::Duration;

    use super::*;

    /// Writes an executable script through a child `sh`, so this process never holds it open for writing (ETXTBSY).
    fn write_script(path: &Path, script: &str) {
        use std::io::Write;
        let mut sh = Command::new("sh").args(["-c", r#"cat > "$1" && chmod 755 "$1""#, "sh"]).arg(path)
            .stdin(std::process::Stdio::piped()).spawn().unwrap();
        sh.stdin.take().unwrap().write_all(script.as_bytes()).unwrap();
        assert!(sh.wait().unwrap().success(), "can't write {}", path.display());
    }

    /// A fake Claude Code: its init line, one Edit of `file`, then it waits until it is stopped. The model list comes from
    /// the fixtures, as fake-claude.sh gives it. HT-19: a card's run sends its prompt as one stream-json line and keeps stdin
    /// open (`--permission-prompt-tool stdio`), so it reads only that line.
    fn fake_cli(dir: &Path, name: &str, file: &str) -> String {
        let fixtures = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fixtures");
        let init = json!({"type": "system", "subtype": "init", "session_id": "S1", "model": "claude-opus-5-5", "tools": ["Edit"]});
        let edit = json!({"type": "assistant", "message": {"role": "assistant", "content": [{"type": "tool_use", "id": "tu1", "name": "Edit",
            "input": {"file_path": file}}]}, "session_id": "S1"});
        let path = dir.join(name);
        write_script(&path, &format!(
            "#!/bin/sh\ncase \" $* \" in *\" --permission-prompt-tool stdio \"*) read -r _ ;;\n\
             *\" --input-format stream-json \"*) read -r _; cat '{fixtures}/models-init.jsonl'; cat > /dev/null; exit 0 ;;\n\
             *) cat > /dev/null ;; esac\nprintf '%s\\n' '{init}' '{edit}'\nexec perl -e 'sleep 600'\n"));
        path.to_str().unwrap().to_string()
    }

    fn git_repo(dir: &Path) -> PathBuf {
        let repo = dir.join("repo");
        std::fs::create_dir(&repo).unwrap();
        for a in [&["init", "-q", "-b", "main"][..], &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "--allow-empty", "-m", "i"][..]] {
            assert!(Command::new("git").args(a).current_dir(&repo).status().unwrap().success());
        }
        repo
    }

    /// Hersir with project KADE on a git repository, its Backend Agent on Opus 5.5 at high effort. HT-22: on its own line,
    /// not on Default, whose runs don't read its own model and effort.
    fn with_repo() -> (T, PathBuf, String) {
        let t = setup();
        let repo = git_repo(t._dir.path());
        let first = gizai_lib::test_task(&t.st, repo.to_str().unwrap(), "backend");
        let agent = tasks::get(&t.st.db, &first).unwrap().assignee_id.expect("the card's agent");
        t.st.db.write(None, |w| {
            w.conn().execute("UPDATE agent_configs SET model='claude-opus-5-5', effort='high', runs_on_default=0 WHERE actor_id=?1", [&agent])?;
            Ok(())
        }).unwrap();
        gizai_core::settings::set(&t.st.db, "max_concurrent_runs", &12u32).unwrap();
        (t, repo, first)
    }

    /// show_progress once `ok` holds for it (at most 15 s).
    async fn progress_when(t: &T, ok: impl Fn(&Value) -> bool) -> Value {
        for _ in 0..150 {
            let v = t.progress("KADE").await;
            if ok(&v) {
                return v;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("never: {}", t.progress("KADE").await);
    }

    async fn stop_all(t: &T, runs: Vec<(String, tokio::task::JoinHandle<gizai_lib::runs::RunSummary>)>) {
        for (id, _) in &runs {
            gizai_lib::runs::stop(&t.st, id);
        }
        for (_, done) in runs {
            tokio::time::timeout(Duration::from_secs(30), done).await.expect("the run ended").unwrap();
        }
    }

    #[tokio::test]
    async fn a_running_card_shows_its_agent_newest_step_and_minutes_and_the_cli_model_and_effort() {
        let (t, _repo, card) = with_repo();
        let fake = fake_cli(t._dir.path(), "fake-edit.sh", "src/checkout/Shipping.tsx");
        let started = gizai_lib::runs::start(&t.st, &card, None, Some(fake), "manual").await.unwrap();
        let v = progress_when(&t, |v| v["running"][0]["step"].is_string()).await;
        let task = tasks::get(&t.st.db, &card).unwrap();
        assert_eq!(v["running"], json!([{"task": task.identifier, "title": "Export invoices as CSV", "column": task.state_name, "agent": "Backend Agent",
            "role": "backend", "step": "Edit: src/checkout/Shipping.tsx", "minutes": 0}]), "{v}");
        assert_eq!((v["state"].as_str(), v["minutes"].as_i64(), v["running_count"].as_i64()), (Some("working"), Some(0), Some(1)));
        assert_eq!(v["cli"], json!({"kind": "claude_code", "name": "Claude Code"}));
        assert_eq!((v["model"].as_str(), v["effort"].as_str()), (Some("claude-opus-5-5"), Some("high")));
        let strip: i64 = columns(&v).iter().map(|c| c.2).sum();
        assert_eq!(strip, v["open"].as_i64().unwrap() + v["done"].as_i64().unwrap());

        stop_all(&t, vec![started]).await;
        let v = t.progress("KADE").await;
        assert_eq!((v["state"].as_str(), v["running"].clone(), v["running_count"].as_i64(), &v["minutes"], &v["cli"]),
                   (Some("idle"), json!([]), Some(0), &Value::Null, &Value::Null), "{v}");
    }

    #[tokio::test]
    async fn only_qa_running_is_testing_and_a_builder_beside_it_is_working() {
        let (t, _repo, card) = with_repo();
        let fake = fake_cli(t._dir.path(), "fake-edit.sh", "tests/checkout.test.ts");
        let kade = projects::list(&t.st.db).unwrap().into_iter().find(|p| p.key == "KADE").unwrap().id;
        let qa = team::add_agent(&t.st.db, &t.st.you_id, &t.team_id, AgentInput { name: "QA Agent 2".into(), role_key: "qa".into(), ..Default::default() }).unwrap();
        let tested = tasks::create(&t.st.db, &t.st.you_id, TaskInput { project_id: kade, title: "Check the checkout".into(), state_id: Some(t.column("testing")),
            assignee_id: Some(qa.clone()), ..Default::default() }).unwrap();
        let first = gizai_lib::runs::start(&t.st, &tested, Some(qa), Some(fake.clone()), "manual").await.unwrap();
        let v = progress_when(&t, |v| v["running"][0]["step"].is_string()).await;
        assert_eq!((v["state"].as_str(), v["running"][0]["role"].as_str(), v["running"][0]["agent"].as_str()), (Some("testing"), Some("qa"), Some("QA Agent 2")), "{v}");

        let second = gizai_lib::runs::start(&t.st, &card, None, Some(fake), "manual").await.unwrap();
        let v = progress_when(&t, |v| v["running_count"] == json!(2)).await;
        assert_eq!(v["state"].as_str(), Some("working"), "{v}");
        assert_eq!(v["running"].as_array().unwrap().iter().map(|r| r["role"].as_str().unwrap()).collect::<Vec<_>>(), ["qa", "backend"],
                   "the longest running first");
        stop_all(&t, vec![first, second]).await;
    }

    #[tokio::test]
    async fn nine_running_cards_list_eight_cut_long_titles_and_steps_and_stay_under_the_chats_4000_characters() {
        let (t, _repo, _card) = with_repo();
        let long_file = format!("src/{}/Shipping.tsx", "checkout/".repeat(20));
        let fake = fake_cli(t._dir.path(), "fake-long.sh", &long_file);
        let kade = projects::list(&t.st.db).unwrap().into_iter().find(|p| p.key == "KADE").unwrap().id;
        let backend = tasks::get(&t.st.db, &_card).unwrap().assignee_id.unwrap();
        let todo = t.column("ready");
        let mut started = vec![];
        let mut order = vec![];
        for i in 0..9 {
            let title = format!("{i} Ship the checkout's new shipping options to every country in the European Union, with prices per carrier and per weight band");
            let card = tasks::create(&t.st.db, &t.st.you_id, TaskInput { project_id: kade.clone(), title, state_id: Some(todo.clone()),
                assignee_id: Some(backend.clone()), ..Default::default() }).unwrap();
            order.push(tasks::get(&t.st.db, &card).unwrap().identifier);
            started.push(gizai_lib::runs::start(&t.st, &card, None, Some(fake.clone()), "manual").await.unwrap());
        }
        let v = progress_when(&t, |v| v["running"].as_array().is_some_and(|r| r.len() == 8 && r.iter().all(|r| r["step"].is_string()))).await;
        assert_eq!(v["running_count"].as_i64(), Some(9), "{v}");
        let rows = v["running"].as_array().unwrap();
        assert_eq!(rows.iter().map(|r| r["task"].as_str().unwrap().to_string()).collect::<Vec<_>>(), order[..8], "the longest running first");
        for r in rows {
            let (title, step) = (r["title"].as_str().unwrap(), r["step"].as_str().unwrap());
            assert!(title.chars().count() == 101 && title.ends_with('…'), "a title at most 100 characters and …: {title}");
            assert!(step.chars().count() == 101 && step.starts_with("Edit: src/checkout/") && step.ends_with('…'), "{step}");
        }
        let text = v.to_string();
        assert!(text.chars().count() < 4000, "the chat keeps 4000 characters of a tool's result: {} here", text.chars().count());
        stop_all(&t, started).await;
    }
}

// ---- end to end: the Chief calls it in the main chat (the fake Claude Code over Hersir's MCP server) ----

#[cfg(unix)]
mod in_the_chat {
    use std::path::PathBuf;
    use std::time::Duration;

    use gizai_core::chat;
    use gizai_lib::{chat as app_chat, mcp};

    use super::*;

    const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat.py");

    /// The shim binary: target/debug/hersir-mcp, which the crate gizai-mcp builds (built here when missing).
    fn shim() -> PathBuf {
        static BUILT: std::sync::Once = std::sync::Once::new();
        let path = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../target/debug/hersir-mcp"));
        BUILT.call_once(|| {
            if path.is_file() {
                return;
            }
            let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
            let ok = std::process::Command::new(cargo).args(["build", "-q", "-p", "gizai-mcp"])
                .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/..")).status().map(|s| s.success()).unwrap_or(false);
            assert!(ok && path.is_file(), "could not build hersir-mcp (the crate gizai-mcp)");
        });
        path
    }

    /// Your message in the main chat; the fake calls show_progress for `project` and answers. The chat's show_progress
    /// messages after it.
    async fn ask(t: &T, main: &str, project: &str) -> Vec<chat::ChatMessage> {
        let dir = t.st.data_dir.join("chat");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("fake-tool-calls.json"), json!([["show_progress", {"project": project}]]).to_string()).unwrap();
        let (_, done) = app_chat::send(&t.st, Some(main.to_string()), "How far is the Kade portal?".into(), None).await.unwrap();
        let s = tokio::time::timeout(Duration::from_secs(30), done).await.expect("turn finished").unwrap();
        assert_eq!(s.status, "succeeded", "{s:?}");
        chat::messages(&t.st.db, main).unwrap().into_iter().filter(|m| m.tool_name.as_deref() == Some("mcp__hersir__show_progress")).collect()
    }

    fn result(m: &chat::ChatMessage) -> Value {
        let tool = m.tool.clone().expect("the call's tool part");
        assert_eq!(tool["isError"], json!(false), "{tool}");
        serde_json::from_str(tool["result"].as_str().expect("its result, kept with the answer")).expect("whole JSON")
    }

    #[tokio::test]
    async fn the_chief_is_told_to_call_it_and_the_chat_keeps_the_numbers_of_that_moment() {
        let mut t = setup();
        t.st.mcp_shim = Some(shim());
        gizai_core::settings::set(&t.st.db, "claude_bin", &FAKE.to_string()).unwrap();
        let _server = mcp::start(&t.st).unwrap();
        let kade = t.project("Kade portal", "KADE");
        t.cards(&kade, "done", 2);
        t.cards(&kade, "ready", 3);
        let main = app_chat::main_chat(&t.st).unwrap().id;

        let first = ask(&t, &main, "KADE").await;
        assert_eq!(first.len(), 1, "one show_progress call");
        let then = result(&first[0]);
        assert_eq!(columns(&then), want(&[("Done", "done", 2), ("To do", "ready", 3)]), "{then}");
        assert!(gizai_lib::pending::list(&t.st, &main).unwrap().is_empty(), "a read: nothing waits for your OK");

        // the Chief's prompt says when to call it, with your name
        let calls = std::fs::read_to_string(t.st.data_dir.join("chat/fake-calls.jsonl")).unwrap();
        let argv: Vec<String> = serde_json::from_value(serde_json::from_str::<Value>(calls.lines().last().unwrap()).unwrap()["argv"].clone()).unwrap();
        let system = &argv[argv.iter().position(|a| a == "--append-system-prompt").expect("a system prompt") + 1];
        let you = gizai_core::users::list(&t.st.db).unwrap().into_iter().find(|p| p.id == t.st.you_id).unwrap().name;
        let line = format!("- When {you} asks how far a project is, call show_progress with the project. Hersir shows its result as a block under \
            your answer, with the cards per column, what runs and what waits: don't repeat those numbers, say in a sentence or two what stands out.");
        assert!(system.contains(&line), "{system}");

        // the board changes: that answer keeps its numbers; a new question gets the new ones, taken later
        t.cards(&kade, "ready", 4);
        tokio::time::sleep(Duration::from_millis(5)).await;
        let both = ask(&t, &main, "KADE").await;
        assert_eq!(both.len(), 2);
        assert_eq!((both[0].id.as_str(), result(&both[0])), (first[0].id.as_str(), then.clone()), "the old answer's block: the numbers of then");
        let now = result(&both[1]);
        assert_eq!(columns(&now), want(&[("Done", "done", 2), ("To do", "ready", 7)]));
        assert!(now["at"].as_i64().unwrap() > then["at"].as_i64().unwrap(), "{now}");
    }
}
