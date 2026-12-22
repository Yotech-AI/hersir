//! HT-25 QA: the status bar on top of the chat (`status_bar.rs`), one chip per project.
//! - `build` from fixtures: each state of the states sheet (asks, hold, working, testing, review, idle), in the bar's order
//!   (asks, hold, working and testing by time, review, idle); the CLI, account, model and effort of the live runs (those most
//!   runs use when they differ); the oldest run's start; the cards with a run counted once; what waits for you added up;
//!   done and archived projects left out; the JSON the window gets, word for word as the card's `ProjectStatus`.
//! - `status_bar` on Hersir's own data: a card on hold, cards in Review for you and what the Chief asks about a card each
//!   give their project's chip; a run that starts makes its chip `working` with its model and effort, and its end makes it
//!   `idle` again, with the notices the window reads the bar again on (`READS.status_bar` in src/lib/tables.ts).
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gizai_core::clis::Cli;
use gizai_core::model::*;
use gizai_core::{chat, projects, tasks, team};
use gizai_lib::runs::Note;
use gizai_lib::status_bar::{ProjectStatus, RunLine, Waits, build, status_bar};
use serde_json::json;

const MIN: i64 = 60_000;
const NOW: i64 = 1_765_500_000_000;

/// Projects made in this order; `projects::list` gives the newest first.
fn projects_named(st: &gizai_lib::AppState, names: &[(&str, &str, Option<&str>)]) -> Vec<Project> {
    for (name, key, status) in names {
        projects::create(&st.db, &st.you_id, ProjectInput { name: (*name).into(), key: (*key).into(), status: status.map(String::from),
            ..Default::default() }).unwrap();
    }
    projects::list(&st.db).unwrap()
}

fn id_of(list: &[Project], name: &str) -> String {
    list.iter().find(|p| p.name == name).unwrap_or_else(|| panic!("no project {name}")).id.clone()
}

fn run(project: &str, task: &str, role: &str, model: &str, effort: &str, since_ms: Option<i64>) -> RunLine {
    RunLine { project_id: project.into(), task_id: task.into(), role: role.into(), adapter: None, model: Some(model.into()),
              effort: Some(effort.into()), since_ms }
}

fn claude_2() -> Cli {
    Cli { id: "claude-2".into(), name: "Claude 2".into(), kind: "claude_code".into(), ..Default::default() }
}

fn clis() -> Vec<Cli> {
    vec![Cli { id: "claude_code".into(), name: "Claude Code".into(), kind: "claude_code".into(), ..Default::default() }, claude_2()]
}

fn chip<'a>(bar: &'a [ProjectStatus], name: &str) -> &'a ProjectStatus {
    bar.iter().find(|s| s.project.name == name).unwrap_or_else(|| panic!("no chip for {name}"))
}

fn order(bar: &[ProjectStatus]) -> Vec<(String, String)> {
    bar.iter().map(|s| (s.project.name.clone(), s.state.clone())).collect()
}

/// The sheet's "Everyday" row with one of each state besides: website asks, billing holds a card, hersir runs since two hours,
/// shop-web since ten minutes on three cards, docs only tests, shop-api has two to review, blog is idle. Plus a done and an
/// archived project.
#[test]
fn every_state_from_a_fixture_in_the_bars_order() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let list = projects_named(&st, &[("blog", "BLOG", None), ("website", "WEB", None), ("shop-api", "API", None), ("hersir", "HER", None),
        ("docs", "DOCS", None), ("shop-web", "SHOP", None), ("billing", "BILL", None), ("old", "OLD", Some("done")), ("gone", "GONE", Some("archived"))]);
    let p = |n: &str| id_of(&list, n);
    let runs = vec![
        run(&p("shop-web"), "w1", "frontend", "claude-opus-5-5", "high", Some(NOW - 10 * MIN)),
        run(&p("shop-web"), "w2", "backend", "claude-opus-5-5", "high", Some(NOW - 4 * MIN)),
        run(&p("shop-web"), "w3", "qa", "claude-sonnet-5-5", "medium", Some(NOW - 2 * MIN)),
        // a second run on a card already counted (a QA run beside its builder's) is no extra card
        run(&p("shop-web"), "w3", "qa", "claude-sonnet-5-5", "medium", Some(NOW - MIN)),
        RunLine { adapter: Some("claude-2".into()), ..run(&p("hersir"), "h1", "backend", "claude-fable-5-2", "high", Some(NOW - 120 * MIN)) },
        run(&p("docs"), "d1", "qa", "claude-sonnet-5-5", "low", Some(NOW - 5 * MIN)),
    ];
    let mut waits: HashMap<String, Waits> = HashMap::new();
    waits.insert(p("website"), Waits { asks: 1, ..Default::default() });
    waits.insert(p("billing"), Waits { held: 1, ..Default::default() });
    waits.insert(p("shop-api"), Waits { review: 2, ..Default::default() });
    let bar = build(&list, &runs, &waits, &clis());

    let want: Vec<(String, String)> = [("website", "asks"), ("billing", "hold"), ("hersir", "working"), ("shop-web", "working"), ("docs", "testing"),
        ("shop-api", "review"), ("blog", "idle")].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    assert_eq!(order(&bar), want, "asks, hold, working and testing the longest running first, review, idle; done and archived left out");

    let web = chip(&bar, "shop-web");
    assert_eq!((web.cli_kind.as_deref(), web.account.as_deref()), (Some("claude_code"), Some("Claude Code")), "no adapter on a run: Claude Code");
    assert_eq!((web.model.as_deref(), web.effort.as_deref()), (Some("claude-opus-5-5"), Some("high")), "the model and effort most runs use");
    assert_eq!((web.since_ms, web.active_cards, web.waiting), (Some(NOW - 10 * MIN), 3, 0), "the oldest run's start, three cards");

    let hersir = chip(&bar, "hersir");
    assert_eq!((hersir.cli_kind.as_deref(), hersir.account.as_deref()), (Some("claude_code"), Some("Claude 2")), "the run's own CLI");
    assert_eq!((hersir.model.as_deref(), hersir.effort.as_deref(), hersir.active_cards), (Some("claude-fable-5-2"), Some("high"), 1));

    let docs = chip(&bar, "docs");
    assert_eq!((docs.state.as_str(), docs.active_cards, docs.effort.as_deref()), ("testing", 1, Some("low")), "only QA runs: testing");

    assert_eq!(chip(&bar, "shop-api").waiting, 2, "2 to review");
    assert_eq!(chip(&bar, "billing").waiting, 1, "1 card on hold");
    assert_eq!(chip(&bar, "website").waiting, 1);
    let blog = chip(&bar, "blog");
    assert_eq!((blog.cli_kind.as_ref(), blog.model.as_ref(), blog.effort.as_ref(), blog.since_ms, blog.active_cards, blog.waiting),
               (None, None, None, None, 0, 0), "an idle chip names no CLI, model or time");
}

#[test]
fn a_project_that_asks_comes_first_even_while_it_runs_and_waiting_adds_up() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let list = projects_named(&st, &[("shop-web", "SHOP", None), ("website", "WEB", None)]);
    let (web, site) = (id_of(&list, "shop-web"), id_of(&list, "website"));
    let runs = vec![run(&site, "s1", "backend", "claude-opus-5-5", "high", Some(NOW - MIN)), run(&web, "w1", "backend", "claude-opus-5-5", "high", Some(NOW - 60 * MIN))];
    let mut waits = HashMap::new();
    waits.insert(site.clone(), Waits { asks: 2, held: 1, review: 3 });
    let bar = build(&list, &runs, &waits, &clis());
    assert_eq!(order(&bar)[0], ("website".to_string(), "asks".to_string()), "asks first, before a project that runs longer");
    let s = chip(&bar, "website");
    assert_eq!((s.waiting, s.active_cards, s.model.as_deref()), (6, 1, Some("claude-opus-5-5")), "what waits adds up; its run still counts");

    // on hold beats a run too
    waits.insert(site.clone(), Waits { held: 1, ..Default::default() });
    assert_eq!(chip(&build(&list, &runs, &waits, &clis()), "website").state, "hold");
    // a review waits behind a run: the chip says it runs
    waits.insert(site.clone(), Waits { review: 1, ..Default::default() });
    let s2 = build(&list, &runs, &waits, &clis());
    assert_eq!((chip(&s2, "website").state.as_str(), chip(&s2, "website").waiting), ("working", 1));
}

#[test]
fn model_and_effort_are_those_most_runs_use_and_a_tie_takes_the_first() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let list = projects_named(&st, &[("shop-web", "SHOP", None)]);
    let p = id_of(&list, "shop-web");
    let none = HashMap::new();
    let bar = build(&list, &[run(&p, "a", "backend", "claude-sonnet-5-5", "medium", Some(NOW)), run(&p, "b", "frontend", "claude-opus-5-5", "high", Some(NOW)),
        run(&p, "c", "frontend", "claude-opus-5-5", "medium", Some(NOW))], &none, &clis());
    assert_eq!((bar[0].model.as_deref(), bar[0].effort.as_deref()), (Some("claude-opus-5-5"), Some("medium")), "two of three each");
    let tie = build(&list, &[run(&p, "a", "backend", "claude-sonnet-5-5", "low", Some(NOW)), run(&p, "b", "frontend", "claude-opus-5-5", "high", Some(NOW))],
        &none, &clis());
    assert_eq!((tie[0].model.as_deref(), tie[0].effort.as_deref()), (Some("claude-sonnet-5-5"), Some("low")), "a tie: the first run's");
    // a run without a model or effort (the CLI's default) doesn't count, nor does an empty one
    let gaps = build(&list, &[RunLine { model: None, effort: Some(" ".into()), ..run(&p, "a", "backend", "", "", Some(NOW)) },
        run(&p, "b", "backend", "claude-opus-5-5", "high", Some(NOW))], &none, &clis());
    assert_eq!((gaps[0].model.as_deref(), gaps[0].effort.as_deref()), (Some("claude-opus-5-5"), Some("high")));
}

#[test]
fn a_cli_hersir_doesnt_list_is_named_by_its_id_and_a_starting_run_counts_as_a_card() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let list = projects_named(&st, &[("shop-web", "SHOP", None), ("hersir", "HER", None)]);
    let (web, hersir) = (id_of(&list, "shop-web"), id_of(&list, "hersir"));
    let runs = vec![
        RunLine { adapter: Some("gone-cli".into()), ..run(&web, "w1", "backend", "gpt-5", "high", Some(NOW - 3 * MIN)) },
        // still starting: no start time yet
        run(&hersir, "h1", "backend", "claude-opus-5-5", "high", None),
    ];
    let bar = build(&list, &runs, &HashMap::new(), &clis());
    let w = chip(&bar, "shop-web");
    assert_eq!((w.cli_kind.as_deref(), w.account.as_deref()), (Some("other"), Some("gone-cli")));
    let h = chip(&bar, "hersir");
    assert_eq!((h.state.as_str(), h.since_ms, h.active_cards), ("working", None, 1), "a starting run is a card at work, without a time");
    assert_eq!(order(&bar).iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), ["shop-web", "hersir"], "one with a time first");
}

#[test]
fn no_projects_gives_no_chips_and_the_json_is_the_cards_contract() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    assert_eq!(build(&[], &[], &HashMap::new(), &clis()), vec![], "no projects: the window says Add a project");

    let list = projects_named(&st, &[("shop-web", "SHOP", None), ("blog", "BLOG", None)]);
    st.db.write(None, |w| { w.conn().execute("UPDATE projects SET color='#2f9e6e' WHERE name='shop-web'", [])?; w.conn().execute("UPDATE projects SET color='' WHERE name='blog'", [])?; Ok(()) }).unwrap();
    let list2 = projects::list(&st.db).unwrap();
    assert_eq!(list2.len(), list.len());
    let web = id_of(&list2, "shop-web");
    let bar = build(&list2, &[RunLine { adapter: Some("claude-2".into()), ..run(&web, "w1", "backend", "claude-opus-5-5", "high", Some(NOW)) }],
        &HashMap::new(), &clis());
    let v = serde_json::to_value(&bar).unwrap();
    assert_eq!(v[0], json!({ "project": { "id": web, "name": "shop-web", "color": "#2f9e6e" }, "state": "working", "cliKind": "claude_code",
        "account": "Claude 2", "model": "claude-opus-5-5", "effort": "high", "sinceMs": NOW, "activeCards": 1, "waiting": 0 }));
    assert_eq!(v[1], json!({ "project": { "id": id_of(&list2, "blog"), "name": "blog" }, "state": "idle", "activeCards": 0, "waiting": 0 }),
        "an idle chip leaves out what it doesn't have, an empty colour too");
}

/// Hersir on its own data, with what its window hears.
fn heard_state(dir: &std::path::Path) -> (gizai_lib::AppState, Arc<Mutex<Vec<String>>>) {
    let mut st = gizai_lib::test_state(dir);
    let heard = Arc::new(Mutex::new(vec![]));
    let h = heard.clone();
    st.notify = Arc::new(move |n| if let Note::RowsChanged(t) | Note::RowsChangedInWindow(t) = n { h.lock().unwrap().push(t.to_string()) });
    (st, heard)
}

#[test]
fn what_waits_for_you_gives_its_projects_chip() {
    let tmp = tempfile::tempdir().unwrap();
    let (st, _) = heard_state(tmp.path());
    let list = projects_named(&st, &[("blog", "BLOG", None), ("billing", "BILL", None), ("shop-api", "API", None), ("website", "WEB", None)]);
    let p = |n: &str| id_of(&list, n);
    let card = |project: &str, title: &str| tasks::create(&st.db, &st.you_id, TaskInput { project_id: project.into(), title: title.into(),
        ..Default::default() }).unwrap();
    assert!(status_bar(&st).unwrap().iter().all(|s| s.state == "idle"), "nothing runs and nothing waits");

    // billing: a card on hold for you
    let held = card(&p("billing"), "Pay out");
    tasks::update(&st.db, &st.you_id, &held, TaskPatch { hold: Some("blocked".into()), hold_reason: Some("Which bank?".into()), ..Default::default() }).unwrap();
    // shop-api: two cards in Review for you
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let review = team::get(&st.db, &team_id).unwrap().states.into_iter().find(|s| s.category == "review").unwrap().id;
    for t in ["Orders", "Refunds"] {
        tasks::create(&st.db, &st.you_id, TaskInput { project_id: p("shop-api"), title: t.into(), state_id: Some(review.clone()),
            assignee_id: Some(st.you_id.clone()), ..Default::default() }).unwrap();
    }
    // website: the Chief asks about one of its cards in the main chat
    let site = card(&p("website"), "New home page");
    let lead = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    let (main, _) = chat::main_thread(&st.db, &st.you_id, &lead).unwrap();
    chat::add_item(&st.db, &lead, &main, &chat::NewItem { title: "Which hero image?".into(), kind: "question".into(), task_ids: vec![site.clone()],
        body_md: "Which hero image? I recommend the first.".into(), answers: vec![], run_id: None, recommended: None, questions: vec![] }).unwrap();

    let bar = status_bar(&st).unwrap();
    assert_eq!(order(&bar), [("website", "asks"), ("billing", "hold"), ("shop-api", "review"), ("blog", "idle")].iter()
        .map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>());
    assert_eq!(bar.iter().map(|s| s.waiting).collect::<Vec<_>>(), [1, 1, 2, 0]);
}

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude.sh");

fn git_repo(dir: &std::path::Path) -> std::path::PathBuf {
    let repo = dir.join("repo");
    std::fs::create_dir(&repo).unwrap();
    for a in [&["init", "-q", "-b", "main"][..], &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "--allow-empty", "-m", "i"][..]] {
        assert!(std::process::Command::new("git").args(a).current_dir(&repo).status().unwrap().success());
    }
    repo
}

/// A run that starts makes its project's chip `working`, with the run's CLI, model and its agent's effort; its end makes it
/// idle again. The window reads the bar again on "runs" (the start) and "tasks" (the end), which `READS.status_bar` lists.
#[cfg(unix)]
#[tokio::test]
async fn starting_and_ending_a_run_changes_the_chip() {
    let tmp = tempfile::tempdir().unwrap();
    let (st, heard) = heard_state(tmp.path());
    let repo = git_repo(tmp.path());
    let task = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    let agent = tasks::get(&st.db, &task).unwrap().assignee_id.expect("the card's agent");
    st.db.write(None, |w| { w.conn().execute("UPDATE agent_configs SET model='claude-opus-5-5', effort='high', runs_on_default=0 WHERE actor_id=?1", [&agent])?; Ok(()) }).unwrap();
    tasks::update(&st.db, &st.you_id, &task, TaskPatch { description_md: Some("FAKE_HANG".into()), ..Default::default() }).unwrap();
    let before = status_bar(&st).unwrap();
    assert_eq!(order(&before), [("Kade".to_string(), "idle".to_string())]);

    heard.lock().unwrap().clear();
    let (run_id, done) = gizai_lib::runs::start(&st, &task, None, Some(FAKE.into()), "manual").await.unwrap();
    let bar = status_bar(&st).unwrap();
    let k = &bar[0];
    assert_eq!((k.state.as_str(), k.cli_kind.as_deref(), k.account.as_deref()), ("working", Some("claude_code"), Some("Claude Code")));
    assert_eq!((k.model.as_deref(), k.effort.as_deref(), k.active_cards), (Some("claude-opus-5-5"), Some("high"), 1));
    let since = k.since_ms.expect("the run's start");
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    assert!((now - since).abs() < 60_000, "started just now: {since} vs {now}");
    assert!(heard.lock().unwrap().iter().any(|t| t == "runs"), "the start says runs: {:?}", heard.lock().unwrap());

    heard.lock().unwrap().clear();
    tokio::time::sleep(Duration::from_millis(300)).await;
    gizai_lib::runs::stop(&st, &run_id);
    assert_eq!(done.await.unwrap().status, "cancelled");
    let after = status_bar(&st).unwrap();
    assert_eq!((after[0].state.as_str(), after[0].active_cards, after[0].model.as_ref(), after[0].since_ms), ("idle", 0, None, None));
    assert!(heard.lock().unwrap().iter().any(|t| t == "tasks"), "the end says tasks: {:?}", heard.lock().unwrap());
}
