//! HT-116 QA: worktrees clean up by themselves, stay under a cap per project, and Settings → Data removes them in the
//! background. Hersir's own pass (`worktrees::sweep`) removes the worktree of a card in Deploy, Done or Cancelled (or
//! archived), and of an idle card past Settings → Data's days; the keep rules (uncommitted changes, commits on neither
//! main nor a remote, an agent working in it) keep one and say why once. A card keeps one worktree for its builder, QA and
//! fix rounds. At the cap a new card takes over or replaces a finished card's worktree, and starts anyway when none can go.
//! Scratch repositories and the fake Claude Code only.
// Linux and macOS only: these tests run shell scripts as fake programs, which Windows can't start.
#![cfg(unix)]
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use gizai_core::ids::now_ms;
use gizai_lib::worktrees;

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude.sh");
const DAY: i64 = 24 * 60 * 60 * 1000;

fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git").args(args).current_dir(dir).output().unwrap();
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8(o.stdout).unwrap().trim().to_string()
}

/// A main checkout that ignores build output and .env.
fn git_repo(dir: &Path) -> PathBuf {
    let repo = dir.join("repo");
    std::fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    std::fs::write(repo.join(".gitignore"), ".env\ntarget/\n").unwrap();
    git(&repo, &["add", ".gitignore"]);
    git(&repo, &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "-m", "init"]);
    repo
}

fn commit(dir: &Path, name: &str) {
    std::fs::write(dir.join(name), name).unwrap();
    git(dir, &["add", name]);
    git(dir, &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "-m", name]);
}

fn state_id(st: &gizai_lib::AppState, category: &str) -> String {
    let team_id = gizai_core::team::list(&st.db).unwrap()[0].id.clone();
    gizai_core::team::get(&st.db, &team_id).unwrap().states.into_iter().find(|s| s.category == category).unwrap().id
}

/// Moves the card to the column of `category` by hand; Cancelled (the default board has none) is set in the database.
fn move_to(st: &gizai_lib::AppState, task: &str, category: &str) {
    if category == "cancelled" {
        st.db.write(None, |w| { w.conn().execute("UPDATE tasks SET state_category = 'cancelled' WHERE id = ?1", [task])?; Ok(()) }).unwrap();
        return;
    }
    gizai_core::tasks::move_to(&st.db, &st.you_id, task, &state_id(st, category), "").unwrap();
}

/// To do is Manual, so the queue doesn't start the next card by itself as a run ends.
fn manual_todo(st: &gizai_lib::AppState) {
    gizai_core::columns::set_column(&st.db, &st.you_id, &state_id(st, "ready"),
        gizai_core::columns::ColumnInput { auto: Some(false), ..Default::default() }).unwrap();
}

fn identifier(st: &gizai_lib::AppState, task: &str) -> String { gizai_core::tasks::get(&st.db, task).unwrap().identifier }
fn branch(st: &gizai_lib::AppState, task: &str) -> String { gizai_core::tasks::get(&st.db, task).unwrap().branch.unwrap() }
fn worktree_dir(st: &gizai_lib::AppState, task: &str) -> PathBuf { st.data_dir.join("worktrees").join("KADE").join(identifier(st, task)) }

fn has_branch(repo: &Path, b: &str) -> bool {
    Command::new("git").args(["rev-parse", "--verify", "--quiet", &format!("refs/heads/{b}")]).current_dir(repo).status().unwrap().success()
}

/// The worktrees git knows of in the project's part of Hersir's worktree folder.
fn worktrees_of(st: &gizai_lib::AppState, repo: &Path) -> Vec<String> {
    let base = st.data_dir.join("worktrees").join("KADE");
    git(repo, &["worktree", "list", "--porcelain"]).lines().filter_map(|l| l.strip_prefix("worktree "))
        .filter(|p| Path::new(p).starts_with(&base)).map(String::from).collect()
}

/// The clean-up lines in the card's activity, oldest first.
fn cleanups(st: &gizai_lib::AppState, task: &str) -> Vec<String> {
    gizai_core::tasks::activity(&st.db, task).unwrap().into_iter()
        .filter_map(|e| e.diff.get("cleanup").and_then(|c| c.as_str()).map(String::from)).collect()
}

/// `n` cards of project KADE that each ran once (a worktree and a branch, nothing committed), in Testing.
async fn worked(st: &gizai_lib::AppState, repo: &Path, n: usize) -> Vec<String> {
    let ids: Vec<String> = (0..n).map(|_| gizai_lib::test_task(st, repo.to_str().unwrap(), "backend")).collect();
    manual_todo(st);
    for t in &ids {
        let s = gizai_lib::runs::run_once(st, t, None, Some(FAKE.into())).await.unwrap();
        assert_eq!(s.status, "succeeded");
    }
    ids
}

fn set_limits(st: &gizai_lib::AppState, idle_days: u32, cap: u32) {
    gizai_core::worktrees::save_limits(&st.db, &gizai_core::worktrees::Limits { idle_days, cap }).unwrap();
}

// ---- 1. removed by itself, with the card's activity saying so ----

#[tokio::test]
async fn hersirs_pass_removes_the_worktree_of_a_card_in_deploy_done_cancelled_or_archived_and_the_activity_says_so() {
    let tmp = real_tempdir();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    let ids = worked(&st, &repo, 5).await;
    let (deploy, done, cancelled, archived, testing) = (&ids[0], &ids[1], &ids[2], &ids[3], &ids[4]);
    move_to(&st, deploy, "deploy");
    move_to(&st, done, "done");
    move_to(&st, cancelled, "cancelled");
    move_to(&st, archived, "done");
    gizai_core::tasks::archive(&st.db, &st.you_id, archived).unwrap();
    let wts: Vec<PathBuf> = ids.iter().map(|t| worktree_dir(&st, t)).collect();
    let branches: Vec<String> = ids.iter().map(|t| branch(&st, t)).collect();
    assert!(wts.iter().all(|w| w.is_dir()));

    let out = worktrees::sweep(&st, now_ms());
    let mut swept: Vec<&str> = out.iter().filter(|r| r.removed).map(|r| r.task_id.as_str()).collect();
    swept.sort();
    let mut want = vec![deploy.as_str(), done.as_str(), cancelled.as_str(), archived.as_str()];
    want.sort();
    assert_eq!(swept, want, "{out:?}");
    for w in &wts[..4] {
        assert!(!w.exists(), "{} is gone", w.display());
    }
    assert!(wts[4].is_dir(), "a card in Testing keeps its worktree");
    assert_eq!(worktrees_of(&st, &repo), [wts[4].to_string_lossy().to_string()]);
    // nothing was committed, so main has every commit of its branch: the branch goes too
    assert_eq!(cleanups(&st, deploy), [format!("removed its worktree and deleted branch {} after it went to Deploy", branches[0])]);
    assert_eq!(cleanups(&st, done), [format!("removed its worktree and deleted branch {} after it went to Done", branches[1])]);
    assert_eq!(cleanups(&st, archived), [format!("removed its worktree and deleted branch {} after it was archived", branches[3])]);
    let c = cleanups(&st, cancelled);
    assert!(c.len() == 1 && c[0].starts_with(&format!("removed its worktree and deleted branch {} after it went to ", branches[2])), "{c:?}");
    assert!(cleanups(&st, testing).is_empty());
    assert!(!has_branch(&repo, &branches[1]) && has_branch(&repo, &branches[4]));

    // the next pass has nothing left to do, and says nothing more
    assert!(worktrees::sweep(&st, now_ms()).is_empty());
    assert_eq!(cleanups(&st, done).len(), 1);
}

#[tokio::test]
async fn a_finished_cards_branch_with_commits_main_doesnt_have_is_kept_when_its_worktree_goes() {
    let tmp = real_tempdir();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    // a remote the card's branch was pushed to: its commit is on a remote, so the worktree may go
    let bare = tmp.path().join("origin.git");
    git(tmp.path(), &["clone", "-q", "--bare", repo.to_str().unwrap(), bare.to_str().unwrap()]);
    git(&repo, &["remote", "add", "origin", bare.to_str().unwrap()]);
    let ids = worked(&st, &repo, 1).await;
    let a = &ids[0];
    let (wt, b) = (worktree_dir(&st, a), branch(&st, a));
    commit(&wt, "feature.rs");
    git(&wt, &["push", "-q", "origin", &b]);
    move_to(&st, a, "done");

    let out = worktrees::sweep(&st, now_ms());
    assert!(out.len() == 1 && out[0].removed, "{out:?}");
    assert!(!wt.exists());
    assert!(has_branch(&repo, &b), "the branch keeps its commit");
    assert_eq!(cleanups(&st, a), [format!("removed its worktree and kept branch {b}, which has commits main doesn't after it went to Done")]);
}

// ---- 2. the keep rules, said once ----

#[tokio::test]
async fn hersirs_pass_keeps_uncommitted_changes_and_unpushed_commits_and_says_why_once() {
    let tmp = real_tempdir();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    let ids = worked(&st, &repo, 3).await;
    let (dirty, unpushed, ignored) = (&ids[0], &ids[1], &ids[2]);
    let (dirty_wt, unpushed_wt, ignored_wt) = (worktree_dir(&st, dirty), worktree_dir(&st, unpushed), worktree_dir(&st, ignored));
    std::fs::write(dirty_wt.join("draft.md"), "unsaved\n").unwrap();
    commit(&unpushed_wt, "only-here.rs");
    // ignored files (.env, a build folder) don't keep a worktree
    std::fs::write(ignored_wt.join(".env"), "APP_KEY=x\n").unwrap();
    std::fs::create_dir_all(ignored_wt.join("target/debug")).unwrap();
    std::fs::write(ignored_wt.join("target/debug/a.rlib"), "x").unwrap();
    for t in &ids {
        move_to(&st, t, "done");
    }

    for _ in 0..3 {
        worktrees::sweep(&st, now_ms());
    }
    assert!(dirty_wt.join("draft.md").is_file(), "uncommitted work stays");
    assert!(unpushed_wt.is_dir() && has_branch(&repo, &branch(&st, unpushed)), "a commit only this computer has stays");
    assert!(!ignored_wt.exists(), "ignored files go with the worktree");
    assert_eq!(cleanups(&st, dirty), ["kept its worktree: it has uncommitted changes"], "said once, not at every pass");
    assert_eq!(cleanups(&st, unpushed),
               [format!("kept its worktree: branch {} has 1 commit that is on neither main nor a remote", branch(&st, unpushed))]);

    // once the change is committed and gone, the next pass removes it
    std::fs::remove_file(dirty_wt.join("draft.md")).unwrap();
    let out = worktrees::sweep(&st, now_ms());
    assert!(out.iter().any(|r| r.task_id == *dirty && r.removed), "{out:?}");
    assert!(!dirty_wt.exists());
    assert_eq!(cleanups(&st, unpushed).len(), 1, "still said once");
}

#[tokio::test]
async fn hersirs_pass_leaves_a_worktree_an_agent_works_in() {
    let tmp = real_tempdir();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    let ids = worked(&st, &repo, 1).await;
    let a = &ids[0];
    move_to(&st, a, "done");
    let wt = worktree_dir(&st, a);
    gizai_core::tasks::update(&st.db, &st.you_id, a, gizai_core::model::TaskPatch { description_md: Some("FAKE_HANG".into()), ..Default::default() }).unwrap();
    let agent = gizai_core::team::all_agents(&st.db).unwrap().into_iter().find(|(_, m)| m.role_key == "backend").unwrap().1.actor_id;
    let (run, finished) = gizai_lib::runs::start(&st, a, Some(agent), Some(FAKE.into()), "manual").await.unwrap();
    assert!(gizai_lib::runs::live(&st).iter().any(|l| l.task_id == *a));

    let out = worktrees::sweep(&st, now_ms());
    assert!(out.iter().all(|r| !r.removed), "{out:?}");
    assert!(wt.is_dir());

    gizai_lib::runs::stop(&st, &run);
    finished.await.unwrap();
    gizai_lib::runs::stop_all(&st, Duration::from_secs(10)).await;
}

// ---- 1. an idle card's worktree, after Settings → Data's days ----

#[tokio::test]
async fn an_idle_cards_worktree_goes_after_the_days_a_card_in_a_work_column_stays_and_0_keeps_them() {
    let tmp = real_tempdir();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    let ids = worked(&st, &repo, 4).await;
    let (review, todo, working, kept) = (&ids[0], &ids[1], &ids[2], &ids[3]);
    move_to(&st, review, "review");
    move_to(&st, todo, "ready");
    move_to(&st, kept, "review");
    // `working` stays in Testing, a work column
    std::fs::write(worktree_dir(&st, kept).join("draft.md"), "unsaved\n").unwrap();
    assert_eq!(gizai_core::worktrees::limits(&st.db), gizai_core::worktrees::Limits { idle_days: 14, cap: 10 }, "the defaults");

    // 13 days on: nothing is idle yet
    assert!(worktrees::sweep(&st, now_ms() + 13 * DAY).iter().all(|r| !r.removed));
    assert!(ids.iter().all(|t| worktree_dir(&st, t).is_dir()));

    // 0 keeps them
    set_limits(&st, 0, 10);
    assert!(worktrees::sweep(&st, now_ms() + 100 * DAY).is_empty());
    assert!(ids.iter().all(|t| worktree_dir(&st, t).is_dir()));

    // 15 days on with 14: Review and To do go, Testing stays, and so does the one with uncommitted changes
    set_limits(&st, 14, 10);
    let out = worktrees::sweep(&st, now_ms() + 15 * DAY);
    let mut gone: Vec<&str> = out.iter().filter(|r| r.removed).map(|r| r.task_id.as_str()).collect();
    gone.sort();
    let mut want = vec![review.as_str(), todo.as_str()];
    want.sort();
    assert_eq!(gone, want, "{out:?}");
    assert!(!worktree_dir(&st, review).exists() && !worktree_dir(&st, todo).exists());
    assert!(worktree_dir(&st, working).is_dir(), "a card in a work column keeps its worktree");
    assert!(worktree_dir(&st, kept).join("draft.md").is_file());
    let r = cleanups(&st, review);
    assert!(r.len() == 1 && r[0].ends_with("after 14 days untouched in Review"), "{r:?}");
    assert_eq!(cleanups(&st, kept), ["kept its worktree: it has uncommitted changes"]);
}

#[tokio::test]
async fn settings_data_saves_the_two_worktree_settings_and_refuses_values_outside_their_ranges() {
    let tmp = real_tempdir();
    let st = gizai_lib::test_state(tmp.path());
    let s = gizai_lib::runs::get_settings(&st);
    assert_eq!((s.worktree_idle_days, s.worktree_cap), (Some(14), Some(10)));
    let save = |idle: Option<u32>, cap: Option<u32>| {
        let mut s = gizai_lib::runs::get_settings(&st);
        s.worktree_idle_days = idle;
        s.worktree_cap = cap;
        gizai_lib::runs::save_settings(&st, &s)
    };
    save(Some(0), Some(1)).unwrap();
    assert_eq!(gizai_core::worktrees::limits(&st.db), gizai_core::worktrees::Limits { idle_days: 0, cap: 1 });
    save(None, None).unwrap();
    assert_eq!(gizai_core::worktrees::limits(&st.db), gizai_core::worktrees::Limits { idle_days: 0, cap: 1 }, "left out keeps what was saved");
    assert!(save(Some(366), Some(10)).unwrap_err().contains("from 0 to 365 days"));
    assert!(save(Some(14), Some(0)).unwrap_err().contains("from 1 to 100"));
    assert!(save(Some(14), Some(101)).is_err());
    assert_eq!(gizai_core::worktrees::limits(&st.db), gizai_core::worktrees::Limits { idle_days: 0, cap: 1 }, "a refused save changes nothing");
}

// ---- 3. one worktree per card across all its runs ----

#[tokio::test]
async fn builder_qa_and_a_fix_round_on_one_card_use_the_same_worktree() {
    let tmp = real_tempdir();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    let ids = worked(&st, &repo, 1).await;
    let a = &ids[0];
    let team_id = gizai_core::team::list(&st.db).unwrap()[0].id.clone();
    let qa = gizai_core::team::add_agent(&st.db, &st.you_id, &team_id, gizai_core::model::AgentInput {
        name: "QA Agent".into(), role_key: "qa".into(), ..Default::default() }).unwrap();
    let backend = gizai_core::team::all_agents(&st.db).unwrap().into_iter().find(|(_, m)| m.role_key == "backend").unwrap().1.actor_id;
    // QA, then the builder again (a fix round), then QA again
    for agent in [&qa, &backend, &qa] {
        gizai_lib::runs::run_once(&st, a, Some(agent.clone()), Some(FAKE.into())).await.unwrap();
    }
    let runs = gizai_core::runs::list_for_task(&st.db, a).unwrap();
    assert_eq!(runs.len(), 4);
    let wt = worktree_dir(&st, a);
    assert!(runs.iter().all(|r| r.worktree_path.as_deref() == Some(wt.to_str().unwrap())),
            "{:?}", runs.iter().map(|r| r.worktree_path.clone()).collect::<Vec<_>>());
    assert!(runs.iter().all(|r| r.branch.as_deref() == Some(branch(&st, a).as_str())));
    assert_eq!(worktrees_of(&st, &repo), [wt.to_string_lossy().to_string()], "one worktree, never a second");
}

// ---- 4. a cap per project ----

#[tokio::test]
async fn at_the_cap_a_new_card_takes_over_a_finished_cards_worktree() {
    let tmp = real_tempdir();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    set_limits(&st, 14, 1);
    let ids = worked(&st, &repo, 1).await;
    move_to(&st, &ids[0], "done");
    let b = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    gizai_lib::runs::run_once(&st, &b, None, Some(FAKE.into())).await.unwrap();
    assert!(!worktree_dir(&st, &ids[0]).exists());
    assert_eq!(worktrees_of(&st, &repo), [worktree_dir(&st, &b).to_string_lossy().to_string()], "still one: at the cap");
}

#[tokio::test]
async fn at_the_cap_the_oldest_finished_worktree_that_may_go_makes_room_and_its_card_says_so() {
    let tmp = real_tempdir();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    let ids = worked(&st, &repo, 3).await;
    let (older, newer, kept) = (&ids[0], &ids[1], &ids[2]);
    // a card in Deploy is finished, but only Done and Cancelled are taken over: at the cap it is removed instead
    move_to(&st, kept, "deploy");
    std::fs::write(worktree_dir(&st, kept).join("draft.md"), "unsaved\n").unwrap();
    move_to(&st, older, "deploy");
    std::thread::sleep(Duration::from_millis(20));
    move_to(&st, newer, "deploy");
    set_limits(&st, 14, 3);
    let older_branch = branch(&st, older);

    let c = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    gizai_lib::runs::run_once(&st, &c, None, Some(FAKE.into())).await.unwrap();
    let left = worktrees_of(&st, &repo);
    assert_eq!(left.len(), 3, "{left:?}");
    assert!(worktree_dir(&st, &c).is_dir());
    assert!(worktree_dir(&st, kept).join("draft.md").is_file(), "the keep rules decide: uncommitted work stays");
    let gone: Vec<&String> = [older, newer].into_iter().filter(|t| !worktree_dir(&st, t).exists()).collect();
    assert_eq!(gone, [older], "the oldest finished one goes");
    let said = cleanups(&st, older);
    assert_eq!(said, [format!("removed its worktree and deleted branch {older_branch} to make room for {}: Kade had 3 worktrees, its cap is 3",
                              identifier(&st, &c))]);
}

#[tokio::test]
async fn at_the_cap_with_none_that_may_go_the_card_starts_anyway_and_the_list_shows_the_project_over_its_cap() {
    let tmp = real_tempdir();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    let ids = worked(&st, &repo, 2).await;
    // one finished with uncommitted work, one still in Testing: neither may go
    move_to(&st, &ids[0], "done");
    std::fs::write(worktree_dir(&st, &ids[0]).join("draft.md"), "unsaved\n").unwrap();
    set_limits(&st, 14, 2);
    let c = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    let s = gizai_lib::runs::run_once(&st, &c, None, Some(FAKE.into())).await.unwrap();
    assert_eq!(s.status, "succeeded", "it starts anyway");
    assert_eq!(worktrees_of(&st, &repo).len(), 3);
    assert!(ids.iter().all(|t| worktree_dir(&st, t).is_dir()));
    // Settings → Data gets every card's worktree of the project, more than the cap (the page says it is over its cap)
    let list = worktrees::list(&st).unwrap();
    assert_eq!(list.iter().filter(|w| w.project_key == "KADE").count(), 3);
    assert_eq!(gizai_core::worktrees::limits(&st.db).cap, 2);
}

// ---- 6. Remove in Settings → Data, in the background ----

fn wait_for_removal(st: &gizai_lib::AppState) -> worktrees::RemovalJob {
    let until = std::time::Instant::now() + Duration::from_secs(60);
    loop {
        let j = worktrees::removal(st).expect("a removal");
        if !j.running {
            return j;
        }
        assert!(std::time::Instant::now() < until, "the removal never ended: {j:?}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[tokio::test]
async fn remove_runs_in_the_background_with_progress_and_ends_with_a_result_per_worktree_one_kept_doesnt_stop_the_rest() {
    let tmp = real_tempdir();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    let ids = worked(&st, &repo, 4).await;
    let (a, dirty, c, testing) = (&ids[0], &ids[1], &ids[2], &ids[3]);
    for t in [a, dirty, c] {
        move_to(&st, t, "done");
    }
    std::fs::write(worktree_dir(&st, dirty).join("draft.md"), "unsaved\n").unwrap();
    std::fs::create_dir_all(worktree_dir(&st, a).join("target")).unwrap();
    std::fs::write(worktree_dir(&st, a).join("target/big.bin"), vec![7u8; 300_000]).unwrap();
    // Settings → Data lists every card's worktree (Testing too), by project, with what Hersir does by itself
    let list = worktrees::list(&st).unwrap();
    assert_eq!(list.len(), 4);
    let t = list.iter().find(|w| &w.task_id == testing).unwrap();
    assert_eq!((t.column.as_str(), t.category.as_str(), t.finished, t.project_key.as_str()), ("Testing", "testing", false, "KADE"));
    assert!(list.iter().filter(|w| &w.task_id != testing).all(|w| w.finished && w.column == "Done"));
    let a_bytes = list.iter().find(|w| &w.task_id == a).unwrap().bytes;
    assert!(a_bytes >= 300_000, "{a_bytes}");
    assert!(worktrees::removal(&st).is_none(), "none before the first");
    assert!(worktrees::start_removal(&st, vec![], false).is_err());

    let order = vec![a.clone(), dirty.clone(), "no-such-card".to_string(), c.clone(), testing.clone()];
    let started = worktrees::start_removal(&st, order.clone(), false).unwrap();
    assert!(started.running && started.total == 5 && started.done == 0, "it returns at once: {started:?}");
    let j = wait_for_removal(&st);
    assert_eq!((j.total, j.done, j.removed), (5, 5, 3), "{j:?}");
    assert_eq!(j.results.iter().map(|r| r.task_id.clone()).collect::<Vec<_>>(), order, "a result per worktree, in the order asked");
    let by = |id: &str| j.results.iter().find(|r| r.task_id == id).unwrap().clone();
    assert!(by(a).removed && by(a).bytes == a_bytes, "{:?}", by(a));
    assert_eq!(j.freed, by(a).bytes + by(c).bytes + by(testing).bytes);
    assert!(!by(dirty).removed && by(dirty).note.contains("it has uncommitted changes"), "{:?}", by(dirty));
    assert_eq!((by("no-such-card").removed, by("no-such-card").note.as_str()), (false, "has no worktree"));
    assert!(by(c).removed, "the rest go on after one that stays");
    assert!(by(testing).removed, "you may remove any card's worktree");
    assert!(worktree_dir(&st, dirty).join("draft.md").is_file());
    assert_eq!(j.current, None);
    assert!(cleanups(&st, a).iter().any(|l| l.ends_with("in Settings → Data")), "{:?}", cleanups(&st, a));

    // Remove anyway on the one that stayed: its change goes into git's stash first
    worktrees::start_removal(&st, vec![dirty.clone()], true).unwrap();
    let j = wait_for_removal(&st);
    assert!(j.anyway && j.removed == 1 && j.results[0].removed, "{j:?}");
    assert!(!worktree_dir(&st, dirty).exists());
    assert!(git(&repo, &["stash", "list", "--format=%gs"]).contains(&format!("{} leftover, removed in Settings", identifier(&st, dirty))));
}

#[test]
fn a_removal_that_takes_too_long_is_stopped_and_said_so() {
    use gizai_agents::worktree::too_long;
    assert_eq!(too_long(worktrees::REMOVE_LIMIT), "it took longer than 5 minutes, so Hersir stopped it");
    assert_eq!(too_long(Duration::from_secs(60)), "it took longer than 1 minute, so Hersir stopped it");
    assert_eq!(too_long(Duration::from_secs(90)), "it took longer than 90 seconds, so Hersir stopped it");
    assert_eq!(worktrees::REMOVE_LIMIT, Duration::from_secs(300));
}

/// A temp folder by its real path, the way git and Hersir report it (macOS's /var is /private/var).
fn real_tempdir() -> tempfile::TempDir {
    let base = std::env::temp_dir().canonicalize().unwrap();
    tempfile::tempdir_in(base).unwrap()
}
