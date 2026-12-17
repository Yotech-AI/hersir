//! GA-86: the Team Lead's merge_pull_request, end to end with a fake gh and "GitHub" as local bare repositories. A pull
//! request that meets every rule is merged with a merge commit, the card gets the Team Lead's comment, moves to Deploy
//! and its worktree is cleaned up, and a notification and the activity say the Team Lead merged it. Each rule that fails
//! refuses with its reason and merges nothing. A board check may merge; a chat answer after an outside tool may not (HT-18: the next answer may).
//! Only a person switches a project's Team Lead may merge.
//! HT-64: when GitHub itself refuses the merge (a conflict, a rule of the branch, the branch behind, or `gh pr merge` failing
//! with GitHub's answer), the card goes on hold with GitHub's words (`merge_conflict` for a conflict, else `blocked`), and its
//! project's Coordinator gets it as a held finding. No answer from GitHub, and Hersir's own rules, still change nothing.
// Linux and macOS only: these tests run shell scripts as fake programs, which Windows can't start.
#![cfg(unix)]
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use gizai_core::model::*;
use gizai_core::{board as core_board, comments, projects, runs as core_runs, settings, tasks, team};
use gizai_lib::notifications::{self, Desktop, Notice};
use gizai_lib::{AppState, tools};
use serde_json::{Value, json};

use crate::main_chat;

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude.sh");
const LINK: &str = "https://github.com/acme/shop";

fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git").args(args).current_dir(dir).output().unwrap();
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8(o.stdout).unwrap().trim().to_string()
}

/// "GitHub" (a bare repository under tmp/github) and the project's local clone of https://github.com/acme/shop. The
/// clone's git config sends https://github.com/acme/ there and allows no transport but local files, so nothing here
/// can reach the real GitHub.
fn github(tmp: &Path) -> PathBuf {
    let src = tmp.join("src");
    std::fs::create_dir(&src).unwrap();
    git(&src, &["init", "-q", "-b", "main"]);
    git(&src, &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "--allow-empty", "-m", "init"]);
    let bare = tmp.join("github/acme/shop");
    git(tmp, &["clone", "-q", "--bare", src.to_str().unwrap(), bare.to_str().unwrap()]);
    let local = tmp.join("local");
    let rewrite = format!("url.{}/.insteadOf=https://github.com/acme/", tmp.join("github/acme").display());
    git(tmp, &["clone", "-q", "-c", &rewrite, "-c", "protocol.allow=never", "-c", "protocol.file.allow=always",
               "-c", "user.email=t@t", "-c", "user.name=t", LINK, local.to_str().unwrap()]);
    local
}

/// Writes an executable script through a child `sh`, so this process never holds it open for writing (ETXTBSY).
fn write_script(path: &Path, script: &str) {
    use std::io::Write;
    let mut sh = Command::new("sh").args(["-c", r#"cat > "$1" && chmod 755 "$1""#, "sh"]).arg(path)
        .stdin(std::process::Stdio::piped()).spawn().unwrap();
    sh.stdin.take().unwrap().write_all(script.as_bytes()).unwrap();
    assert!(sh.wait().unwrap().success(), "can't write {}", path.display());
}

/// A fake gh: each call's arguments go to dir/gh-args (one line each). `pr list` answers with dir/list.json, `pr view`
/// with dir/view.json. `pr merge` fails with dir/merge.err, else GitHub has merged it: dir/merged.json becomes the list.
fn fake_gh(dir: &Path) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let gh = dir.join("gh");
    write_script(&gh, &format!(r#"#!/bin/sh
d='{d}'
echo "$*" >> "$d/gh-args"
case "$1 $2" in
  "pr list") [ -f "$d/list.json" ] && cat "$d/list.json"; exit 0 ;;
  "pr view") cat "$d/view.json"; exit 0 ;;
  "pr merge")
    if [ -f "$d/merge.err" ]; then cat "$d/merge.err" >&2; exit 1; fi
    cat "$d/merged.json" > "$d/list.json"
    echo "Merged pull request #7"; exit 0 ;;
esac
echo "unknown command: $*" >&2; exit 1
"#, d = dir.display()));
    gh
}

/// gh's `pr list` answer for pull request #7 from `branch`, the card's, with the light fields only (GA-214: no
/// `commits`).
fn list_json(state: &str, head: &str, branch: &str) -> String {
    json!([{"number": 7, "url": format!("{LINK}/pull/7"), "state": state, "isDraft": false, "headRefName": branch, "headRefOid": head}]).to_string()
}

/// A check run of GitHub Actions, as `gh pr view --json statusCheckRollup` gives it.
fn job(name: &str, status: &str, conclusion: Value) -> Value {
    json!({"__typename": "CheckRun", "name": name, "workflowName": "CI", "status": status, "conclusion": conclusion,
           "startedAt": "2026-10-10T10:00:00Z", "completedAt": "2026-10-10T10:06:00Z", "detailsUrl": "https://github.com/acme/shop/actions/runs/1/job/2"})
}

struct T {
    st: AppState,
    task: String,
    lead: String,
    qa: String,
    project: String,
    wt: PathBuf,
    local: PathBuf,
    branch: String,
    /// The commit QA passed: the branch's latest, on "GitHub" too.
    head: String,
    gh: PathBuf,
    shown: Arc<Mutex<Vec<Notice>>>,
    _tmp: tempfile::TempDir,
}

/// Card KADE-1 of project KADE (linked to https://github.com/acme/shop, Team Lead may merge on) after an agent's run
/// (its worktree and branch, one commit, pushed); in Review with testing on, and its QA run (`qa`: an outcome, or none)
/// ended at the branch's latest commit. gh is the fake: pull request #7 is open, mergeable, and its three CI jobs and a
/// commit status succeeded. A Team Lead (Chat on) and a QA Agent; agents paused, so nothing else starts.
async fn setup_with(qa: Option<&str>) -> T {
    let tmp = real_tempdir();
    let mut st = gizai_lib::test_state(tmp.path());
    let shown: Arc<Mutex<Vec<Notice>>> = Arc::default();
    let s2 = shown.clone();
    st.desktop = Desktop { show: Arc::new(move |n| s2.lock().unwrap().push(n)), away: Arc::new(|| false) };
    let local = github(tmp.path());
    let task = gizai_lib::test_task(&st, local.to_str().unwrap(), "backend");
    let project = projects::list(&st.db).unwrap().into_iter().find(|p| p.key == "KADE").unwrap();
    projects::update(&st.db, &st.you_id, &project.id, ProjectInput { name: project.name.clone(), key: project.key.clone(),
        repo_path: project.repo_path.clone(), repo_url: Some(LINK.into()), default_branch: Some("main".into()), lead_may_merge: Some(true),
        ..Default::default() }).unwrap();
    let gh = tmp.path().join("gh");
    settings::set(&st.db, "gh_bin", &fake_gh(&gh).to_string_lossy().to_string()).unwrap();
    gizai_lib::runs::run_once(&st, &task, None, Some(FAKE.into())).await.unwrap();
    let run = core_runs::list_for_task(&st.db, &task).unwrap().remove(0);
    let (wt, branch) = (PathBuf::from(run.worktree_path.unwrap()), run.branch.unwrap());
    commit(&wt, "invoices.csv");
    git(&local, &["push", "-q", "origin", &branch]);
    let head = git(&wt, &["rev-parse", "HEAD"]);
    settings::set(&st.db, "agents_paused", &true).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let lead = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Team Lead".into(), role_key: "lead".into(),
        chat_enabled: Some(true), ..Default::default() }).unwrap();
    let qa_agent = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "QA Agent".into(), role_key: "qa".into(), ..Default::default() }).unwrap();
    let t = T { st, task, lead, qa: qa_agent, project: project.id, wt, local, branch, head, gh, shown, _tmp: tmp };
    t.move_to("review");
    if let Some(outcome) = qa {
        let head = t.head.clone();
        t.qa_run(outcome, &head);
    }
    std::fs::write(t.gh.join("list.json"), list_json("OPEN", &t.head, &t.branch)).unwrap();
    std::fs::write(t.gh.join("merged.json"), list_json("MERGED", &t.head, &t.branch)).unwrap();
    t.view(|_| {});
    t
}

async fn setup() -> T {
    setup_with(Some("qa_pass")).await
}

fn commit(dir: &Path, name: &str) {
    std::fs::write(dir.join(name), name).unwrap();
    git(dir, &["add", name]);
    git(dir, &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "-m", name]);
}

impl T {
    fn col(&self, category: &str) -> String {
        let team = team::get(&self.st.db, &team::list(&self.st.db).unwrap()[0].id).unwrap();
        team.states.iter().find(|s| s.category == category).unwrap().id.clone()
    }
    fn move_to(&self, category: &str) {
        tasks::move_to(&self.st.db, &self.st.you_id, &self.task, &self.col(category), "").unwrap();
    }
    fn task(&self) -> Task {
        tasks::get(&self.st.db, &self.task).unwrap()
    }
    /// A QA run on the card that ended with `outcome` at commit `head`.
    fn qa_run(&self, outcome: &str, head: &str) -> String {
        // created_at is in milliseconds: a later run gets a later time
        std::thread::sleep(std::time::Duration::from_millis(5));
        let wt = self.wt.display().to_string();
        let run = core_runs::create(&self.st.db, &self.qa, &self.task, "qa", "S-qa", &wt, &wt, &self.branch, "/tmp/qa.jsonl").unwrap();
        core_runs::set_head_sha(&self.st.db, &run, head).unwrap();
        core_runs::finish(&self.st.db, &run, "succeeded", Some(&Outcome { outcome: outcome.into(), summary: "Checked".into(), issues: vec![] }),
                          120_000, 0, 0, None).unwrap();
        run
    }
    /// gh's `pr view` answer for #7: open, from the card's branch into main at the commit QA passed, mergeable, every
    /// check green; then `f` changes it.
    fn view(&self, f: impl FnOnce(&mut Value)) {
        let mut v = json!({
            "number": 7, "url": format!("{LINK}/pull/7"), "state": "OPEN", "isDraft": false, "isCrossRepository": false,
            "headRefName": self.branch, "headRefOid": self.head, "baseRefName": "main", "mergeable": "MERGEABLE", "mergeStateStatus": "CLEAN",
            "statusCheckRollup": [
                job("ubuntu-24.04", "COMPLETED", json!("SUCCESS")), job("macos-14", "COMPLETED", json!("SUCCESS")),
                job("windows-latest", "COMPLETED", json!("SUCCESS")),
                {"__typename": "StatusContext", "context": "ci/legacy", "state": "SUCCESS", "startedAt": "2026-10-10T10:00:00Z", "targetUrl": null},
            ],
        });
        f(&mut v);
        std::fs::write(self.gh.join("view.json"), v.to_string()).unwrap();
    }
    async fn merge(&self) -> Result<Value, String> {
        tools::call(&self.st, &self.lead, "merge_pull_request", json!({"task": "KADE-1"})).await
    }
    fn gh_calls(&self) -> Vec<String> {
        std::fs::read_to_string(self.gh.join("gh-args")).unwrap_or_default().lines().map(String::from).collect()
    }
    /// HT-46: the comments on the card by `actor` (a Coordinator's).
    fn comments_by(&self, actor: &str) -> Vec<String> {
        comments::list(&self.st.db, &self.task).unwrap().into_iter().filter(|c| c.author_id == actor).map(|c| c.body_md).collect()
    }
    fn lead_comments(&self) -> Vec<String> {
        comments::list(&self.st.db, &self.task).unwrap().into_iter().filter(|c| c.author_id == self.lead).map(|c| c.body_md).collect()
    }
    fn set_switch(&self, on: bool) {
        let p = projects::get(&self.st.db, &self.project).unwrap();
        projects::update(&self.st.db, &self.st.you_id, &p.id, ProjectInput { name: p.name.clone(), key: p.key.clone(), repo_path: p.repo_path.clone(),
            repo_url: p.repo_url.clone(), default_branch: Some(p.default_branch.clone()), lead_may_merge: Some(on), ..Default::default() }).unwrap();
    }
    /// A refusal: it says `why` and that nothing changed, gh merged nothing, and the card is where it was, with no
    /// comment and no merge in its activity.
    fn refused(&self, e: &str, why: &str, column: &str) {
        assert!(e.contains(why), "expected {why:?} in: {e}");
        assert!(e.contains("Nothing changed"), "{e}");
        assert!(!self.gh_calls().iter().any(|c| c.starts_with("pr merge")), "gh merged nothing: {:?}", self.gh_calls());
        let t = self.task();
        assert_eq!((t.state_name.as_str(), t.pr_state.as_deref()), (column, None), "the card stays");
        assert!(self.lead_comments().is_empty(), "no comment: {:?}", self.lead_comments());
        assert!(!tasks::activity(&self.st.db, &self.task).unwrap().iter().any(|e| e.diff.get("merged").is_some()), "no merge in the activity");
        assert!(self.wt.exists(), "its worktree stays");
        assert!(self.shown.lock().unwrap().is_empty(), "no notification");
    }
    /// HT-64: GitHub refused the merge: the error says `words` and that Hersir put the card on hold `hold` with GitHub's
    /// words; the card stays in Review, on that hold (of the kind merge_refused) with those words as its reason, with no
    /// comment, no merge in its activity and no notification.
    fn held(&self, e: &str, hold: &str, words: &str) {
        assert!(e.contains(words), "expected {words:?} in: {e}");
        assert!(e.contains(&format!("Hersir put it on hold ({hold}) with GitHub's words")) && !e.contains("Nothing changed"), "{e}");
        let t = self.task();
        assert_eq!((t.state_name.as_str(), t.pr_state.as_deref(), t.hold.as_deref(), t.hold_kind.as_deref()),
                   ("Review", None, Some(hold), Some(gizai_core::model::HOLD_MERGE_REFUSED)), "the card is held");
        let reason = t.hold_reason.unwrap_or_default();
        assert!(reason.starts_with("GitHub") && reason.contains(words), "GitHub's words: {reason}");
        assert!(self.lead_comments().is_empty(), "no comment: {:?}", self.lead_comments());
        assert!(!tasks::activity(&self.st.db, &self.task).unwrap().iter().any(|e| e.diff.get("merged").is_some()), "no merge in the activity");
        assert!(self.wt.exists(), "its worktree stays");
        assert!(self.shown.lock().unwrap().is_empty(), "no notification");
    }
    /// You take the card's hold off.
    fn release(&self) {
        tasks::update(&self.st.db, &self.st.you_id, &self.task, TaskPatch { hold: Some(String::new()), ..Default::default() }).unwrap();
        assert_eq!((self.task().hold, self.task().hold_kind), (None, None));
    }
}

// ---- a merge ----

#[tokio::test]
async fn a_pull_request_that_meets_every_rule_is_merged_with_a_merge_commit_and_its_card_moves_to_deploy() {
    let t = setup().await;
    let qa_run = core_runs::list_for_task(&t.st.db, &t.task).unwrap().remove(0);
    assert_eq!(qa_run.outcome.as_deref(), Some("qa_pass"));
    let r = t.merge().await.unwrap();
    assert_eq!((r["ok"].as_bool(), r["done"].as_str()), (Some(true), Some("merged")), "{r}");
    assert_eq!(r["pull_request"], json!({"number": 7, "url": format!("{LINK}/pull/7"), "into": "main", "head": t.head}));
    assert_eq!(r["card"], "moved to Deploy", "{r}");
    assert_eq!(r["qa_run"]["id"], qa_run.id.as_str());
    assert_eq!(r["checks_passed"], json!(["CI / ubuntu-24.04", "CI / macos-14", "CI / windows-latest", "ci/legacy"]));
    // gh: the card's pull request, read, then merged with a merge commit at the commit QA passed; nothing else
    let calls = t.gh_calls();
    assert_eq!(calls[..3], [
        format!("pr list --repo acme/shop --head {} --state all --limit 20 --json number,url,state,isDraft,headRefName,headRefOid,mergeCommit,mergeable,mergeStateStatus", t.branch),
        format!("pr view 7 --repo acme/shop --json {}", gizai_agents::github::DETAIL_FIELDS),
        format!("pr merge 7 --repo acme/shop --merge --match-head-commit {}", t.head),
    ], "{calls:?}");
    assert_eq!(calls.iter().filter(|c| c.starts_with("pr merge")).count(), 1, "{calls:?}");
    // GA-214: the lookup and the check after the merge are light (no commits), and the merged pull request has the
    // branch's latest commit as its own, so nothing asks for its commits
    assert!(!calls.iter().any(|c| c.contains("commits")), "{calls:?}");
    for never in ["--squash", "--rebase", "--admin", "--auto", "--delete-branch", "-d "] {
        assert!(!calls.iter().any(|c| c.contains(never)), "{never}: {calls:?}");
    }
    // the Team Lead's comment: the pull request, its head commit, the QA run and the checks that passed
    let said = t.lead_comments();
    assert_eq!(said.len(), 1, "{said:?}");
    for part in [format!("[#7]({LINK}/pull/7)"), "into main with a merge commit".into(), format!("`{}`", t.head), "QA Agent".into(),
                 qa_run.id.clone(), "4 checks passed: CI / ubuntu-24.04, CI / macos-14, CI / windows-latest, ci/legacy".into()] {
        assert!(said[0].contains(&part), "{part:?} in: {}", said[0]);
    }
    // the card moved on as when you merge: Deploy, its pull request merged, its worktree and local branch cleaned up
    let card = t.task();
    assert_eq!((card.state_name.as_str(), card.state_category.as_str(), card.pr_state.as_deref(), card.pr_url.as_deref()),
               ("Deploy", "deploy", Some("merged"), Some(format!("{LINK}/pull/7").as_str())));
    assert!(!t.wt.exists(), "its worktree is removed");
    assert!(git(&t.local, &["branch", "--list", &t.branch]).is_empty(), "its local branch is deleted");
    // the activity says the Team Lead merged it
    let a = tasks::activity(&t.st.db, &t.task).unwrap();
    let by_lead = a.iter().find(|e| e.diff.get("merged").is_some()).expect("a merge in the activity");
    assert_eq!(by_lead.actor_name.as_deref(), Some("Team Lead"));
    assert_eq!(by_lead.diff, json!({"pullRequest": format!("{LINK}/pull/7"), "merged": true, "head": t.head}));
    assert!(a.iter().any(|e| e.diff == json!({"column": ["Review", "Deploy"]})), "{a:?}");
    // and so does a desktop notification
    let shown = t.shown.lock().unwrap().clone();
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert_eq!((shown[0].title.as_str(), shown[0].body.as_str(), shown[0].route.clone()),
               ("The Chief merged KADE-1's pull request #7", "Export invoices as CSV", format!("#/task/{}", t.task)));
    assert_eq!(shown[0].kind, notifications::Kind::LeadMerged);
    // merged: a second call is refused (not in Review) and merges nothing more
    let e = t.merge().await.unwrap_err();
    assert!(e.contains("is in Deploy, not Review"), "{e}");
    assert_eq!(t.gh_calls().iter().filter(|c| c.starts_with("pr merge")).count(), 1);
}

#[tokio::test]
async fn the_merge_notifies_once_the_inboxs_own_merged_and_waits_for_deploy_notice_does_not_fire_as_well() {
    let t = setup().await;
    // a card assigned to you is in your Inbox in Review, and would be again in Deploy
    tasks::update(&t.st.db, &t.st.you_id, &t.task, TaskPatch { assignee_id: Some(t.st.you_id.clone()), ..Default::default() }).unwrap();
    assert!(notifications::look(&t.st).is_empty(), "the first look takes in what is there");
    t.merge().await.unwrap();
    assert_eq!(t.task().state_name, "Deploy");
    assert!(notifications::look(&t.st).is_empty(), "the Inbox's deploy notice doesn't come as well");
    let titles: Vec<String> = t.shown.lock().unwrap().iter().map(|n| n.title.clone()).collect();
    assert_eq!(titles, ["The Chief merged KADE-1's pull request #7"]);
}

#[tokio::test]
async fn with_the_waiting_switch_off_the_merge_shows_no_notification_but_still_merges() {
    let t = setup().await;
    let mut all = gizai_lib::runs::get_settings(&t.st);
    all.notifications.waiting = false;
    gizai_lib::runs::save_settings(&t.st, &all).unwrap();
    t.merge().await.unwrap();
    assert_eq!(t.task().state_name, "Deploy");
    assert!(t.shown.lock().unwrap().is_empty());
    assert_eq!(t.lead_comments().len(), 1);
}

#[tokio::test]
async fn skipped_and_neutral_checks_count_as_passed() {
    let t = setup().await;
    t.view(|v| {
        v["statusCheckRollup"] = json!([job("ubuntu-24.04", "COMPLETED", json!("SUCCESS")), job("docs", "COMPLETED", json!("SKIPPED")),
                                        job("lint", "COMPLETED", json!("NEUTRAL"))]);
    });
    let r = t.merge().await.unwrap();
    assert_eq!(r["checks_passed"], json!(["CI / ubuntu-24.04", "CI / docs", "CI / lint"]));
    assert_eq!(t.task().state_name, "Deploy");
}

/// HT-122: CI's checks on a card's pull request into main: What to test, ubuntu-24.04 and windows-latest (no macos-15:
/// macOS runs once the merge reaches main), the package jobs skipped as their files didn't change, and CI result.
fn ht122_checks() -> Value {
    json!([
        job("What to test", "COMPLETED", json!("SUCCESS")), job("ubuntu-24.04", "COMPLETED", json!("SUCCESS")),
        job("windows-latest", "COMPLETED", json!("SUCCESS")), job("AUR package changed?", "COMPLETED", json!("SUCCESS")),
        job("Arch Linux (hersir-bin)", "COMPLETED", json!("SKIPPED")), job("Homebrew formula changed?", "COMPLETED", json!("SUCCESS")),
        job("macOS (Homebrew formula)", "COMPLETED", json!("SKIPPED")), job("Scoop package changed?", "COMPLETED", json!("SUCCESS")),
        job("Windows (Scoop)", "COMPLETED", json!("SKIPPED")), job("CI result", "COMPLETED", json!("SUCCESS")),
    ])
}

#[tokio::test]
async fn ht122_a_red_or_cancelled_job_refuses_the_merge_and_a_skipped_macos_job_merges() {
    let t = setup().await;
    // a cancelled job (a macOS runner that never came) and CI result red
    t.view(|v| {
        let mut checks = ht122_checks();
        checks.as_array_mut().unwrap().push(job("macos-15", "COMPLETED", json!("CANCELLED")));
        checks[9] = job("CI result", "COMPLETED", json!("FAILURE"));
        v["statusCheckRollup"] = checks;
    });
    let e = t.merge().await.unwrap_err();
    t.refused(&e, "2 checks on pull request #7 failed: CI / CI result, CI / macos-15", "Review");
    // a red Linux job
    t.view(|v| {
        let mut checks = ht122_checks();
        checks[1] = job("ubuntu-24.04", "COMPLETED", json!("FAILURE"));
        checks[9] = job("CI result", "COMPLETED", json!("FAILURE"));
        v["statusCheckRollup"] = checks;
    });
    let e = t.merge().await.unwrap_err();
    t.refused(&e, "2 checks on pull request #7 failed: CI / ubuntu-24.04, CI / CI result", "Review");
    // CI result still running
    t.view(|v| {
        let mut checks = ht122_checks();
        checks[9] = job("CI result", "IN_PROGRESS", Value::Null);
        v["statusCheckRollup"] = checks;
    });
    let e = t.merge().await.unwrap_err();
    t.refused(&e, "is still running (CI / CI result)", "Review");
    // the new CI's checks with macos-15 skipped: it merges
    t.view(|v| {
        let mut checks = ht122_checks();
        checks.as_array_mut().unwrap().push(job("macos-15", "COMPLETED", json!("SKIPPED")));
        v["statusCheckRollup"] = checks;
    });
    let r = t.merge().await.unwrap();
    assert_eq!((r["ok"].as_bool(), r["done"].as_str()), (Some(true), Some("merged")), "{r}");
    assert!(r["checks_passed"].as_array().unwrap().contains(&json!("CI / macos-15")), "{r}");
    assert_eq!(t.task().state_name, "Deploy");
}

#[tokio::test]
async fn ht122_a_card_without_a_macos_job_merges() {
    let t = setup().await;
    t.view(|v| v["statusCheckRollup"] = ht122_checks());
    let r = t.merge().await.unwrap();
    assert_eq!(r["done"], "merged", "{r}");
    assert_eq!(r["checks_passed"].as_array().unwrap().len(), 10, "{r}");
    assert_eq!(t.task().state_name, "Deploy");
}

#[tokio::test]
async fn when_github_refuses_the_merge_the_card_goes_on_hold_blocked_with_githubs_words_and_no_answer_changes_nothing() {
    let t = setup().await;
    // HT-64: no answer from GitHub (no connection) is no refusal: nothing changes
    std::fs::write(t.gh.join("merge.err"), "error connecting to api.github.com\ncheck your internet connection or https://githubstatus.com\n").unwrap();
    let e = t.merge().await.unwrap_err();
    assert!(e.contains("GitHub didn't merge pull request #7") && e.contains("error connecting to api.github.com") && e.contains("Nothing changed"), "{e}");
    let t2 = t.task();
    assert_eq!((t2.state_name.as_str(), t2.pr_state.as_deref(), t2.hold.as_deref()), ("Review", None, None));
    // GitHub refuses it: on hold blocked, with GitHub's words
    std::fs::write(t.gh.join("merge.err"), "GraphQL: Head branch was modified. Review and try the merge again. (mergePullRequest)\n").unwrap();
    let e = t.merge().await.unwrap_err();
    assert!(e.contains("GitHub didn't merge pull request #7"), "{e}");
    t.held(&e, "blocked", "Head branch was modified. Review and try the merge again.");
    assert!(e.contains("so it waits for a person: don't work around this"), "the Chief's words: {e}");
}

// ---- each rule refuses with its reason and merges nothing ----

#[tokio::test]
async fn refused_when_the_projects_team_lead_may_merge_switch_is_off() {
    let t = setup().await;
    t.set_switch(false);
    let e = t.merge().await.unwrap_err();
    t.refused(&e, "KADE doesn't let you merge: its Chief may merge switch is off", "Review");
    assert!(t.gh_calls().is_empty(), "gh never asked");
}

#[tokio::test]
async fn refused_when_the_card_is_not_in_review() {
    let t = setup().await;
    t.move_to("testing");
    let e = t.merge().await.unwrap_err();
    t.refused(&e, "KADE-1 is in Testing, not Review", "Testing");
    t.move_to("ready");
    let e = t.merge().await.unwrap_err();
    t.refused(&e, "KADE-1 is in To do, not Review", "To do");
    assert!(t.gh_calls().is_empty());
}

#[tokio::test]
async fn refused_when_the_card_has_testing_off() {
    let t = setup().await;
    tasks::update(&t.st.db, &t.st.you_id, &t.task, TaskPatch { testing: Some(false), ..Default::default() }).unwrap();
    assert!(!t.task().testing);
    let e = t.merge().await.unwrap_err();
    t.refused(&e, "KADE-1 has testing off", "Review");
    assert!(t.gh_calls().is_empty());
}

#[tokio::test]
async fn refused_when_qa_never_passed_the_card() {
    let t = setup_with(None).await;
    let e = t.merge().await.unwrap_err();
    t.refused(&e, "QA hasn't passed KADE-1: it has no QA verdict", "Review");
    assert!(t.gh_calls().is_empty());
}

#[tokio::test]
async fn refused_when_the_latest_qa_verdict_is_qa_fail_even_after_an_earlier_pass() {
    let t = setup().await;
    let head = t.head.clone();
    t.qa_run("qa_fail", &head);
    let e = t.merge().await.unwrap_err();
    t.refused(&e, "KADE-1's latest QA verdict is qa_fail", "Review");
    // a later pass counts again
    t.qa_run("qa_pass", &head);
    t.merge().await.unwrap();
    assert_eq!(t.task().state_name, "Deploy");
}

#[tokio::test]
async fn refused_when_a_commit_was_pushed_after_qa() {
    let t = setup().await;
    commit(&t.wt, "late.csv");
    git(&t.local, &["push", "-q", "origin", &t.branch]);
    let new_head = git(&t.wt, &["rev-parse", "HEAD"]);
    t.view(|v| v["headRefOid"] = json!(new_head));
    let e = t.merge().await.unwrap_err();
    t.refused(&e, &format!("QA passed commit {}, but pull request #7's latest commit is {}: something was pushed after QA",
                           &t.head[..7], &new_head[..7]), "Review");
    // QA passes the new commit: then it merges, at that commit
    t.qa_run("qa_pass", &new_head);
    std::fs::write(t.gh.join("merged.json"), list_json("MERGED", &new_head, &t.branch)).unwrap();
    t.merge().await.unwrap();
    assert!(t.gh_calls().contains(&format!("pr merge 7 --repo acme/shop --merge --match-head-commit {new_head}")), "{:?}", t.gh_calls());
}

#[tokio::test]
async fn refused_when_qa_recorded_no_commit() {
    let t = setup_with(None).await;
    let wt = t.wt.display().to_string();
    let run = core_runs::create(&t.st.db, &t.qa, &t.task, "qa", "S-qa", &wt, &wt, &t.branch, "/tmp/qa.jsonl").unwrap();
    core_runs::finish(&t.st.db, &run, "succeeded", Some(&Outcome { outcome: "qa_pass".into(), summary: "ok".into(), issues: vec![] }), 1, 0, 0, None).unwrap();
    let e = t.merge().await.unwrap_err();
    t.refused(&e, "didn't record which commit", "Review");
}

#[tokio::test]
async fn refused_when_github_says_the_pull_request_cannot_be_merged() {
    let t = setup().await;
    // HT-64: a conflict: on hold merge_conflict with GitHub's words; gh merged nothing
    t.view(|v| { v["mergeable"] = json!("CONFLICTING"); v["mergeStateStatus"] = json!("DIRTY"); });
    let e = t.merge().await.unwrap_err();
    t.held(&e, "merge_conflict", "pull request #7 has merge conflicts with main (GitHub: mergeable CONFLICTING, merge state DIRTY)");
    assert!(!t.gh_calls().iter().any(|c| c.starts_with("pr merge")), "{:?}", t.gh_calls());
    // held, it waits for a person: the next merge is refused by Hersir's own rule, and the hold stays as it was
    let e = t.merge().await.unwrap_err();
    assert!(e.contains("KADE-1 is on hold (merge_conflict: GitHub refused the merge: pull request #7 has merge conflicts with main")
            && e.contains("Nothing changed"), "{e}");
    assert_eq!(t.task().hold.as_deref(), Some("merge_conflict"));
    t.release();
    // GitHub hasn't worked it out yet: wait, nothing changes
    t.view(|v| { v["mergeable"] = json!("UNKNOWN"); v["mergeStateStatus"] = json!("UNKNOWN"); });
    let e = t.merge().await.unwrap_err();
    t.refused(&e, "GitHub is still working out whether pull request #7 can be merged", "Review");
    assert_eq!(t.task().hold, None);
    // a rule of the branch (a required review) blocks it: on hold blocked
    t.view(|v| v["mergeStateStatus"] = json!("BLOCKED"));
    let e = t.merge().await.unwrap_err();
    t.held(&e, "blocked", "GitHub blocks merging pull request #7: a rule of main (like a required review) isn't met (GitHub: merge state BLOCKED)");
    t.release();
    // behind main where the branch must be up to date: on hold blocked
    t.view(|v| v["mergeStateStatus"] = json!("BEHIND"));
    let e = t.merge().await.unwrap_err();
    t.held(&e, "blocked", "pull request #7 is behind main and GitHub wants it up to date first (GitHub: merge state BEHIND)");
    assert!(!t.gh_calls().iter().any(|c| c.starts_with("pr merge")), "{:?}", t.gh_calls());
}

#[tokio::test]
async fn githubs_rate_limit_is_no_refusal_and_changes_nothing() {
    // HT-64: the shared GitHub account ran out of calls: GitHub didn't look at the merge, so the card isn't put on hold
    let t = setup().await;
    std::fs::write(t.gh.join("merge.err"), "GraphQL: API rate limit already exceeded for user ID 1234567. (mergePullRequest)\n").unwrap();
    let e = t.merge().await.unwrap_err();
    assert!(e.contains("API rate limit already exceeded") && e.contains("Nothing changed"), "{e}");
    let t2 = t.task();
    assert_eq!((t2.state_name.as_str(), t2.pr_state.as_deref(), t2.hold.as_deref()), ("Review", None, None));
}

#[tokio::test]
async fn gh_failing_without_words_or_on_another_rate_limit_changes_nothing() {
    // HT-64 QA: the other ways GitHub doesn't look at the merge put no hold on the card either: gh exits with an error and
    // says nothing, GitHub's secondary rate limit, an HTTP 429
    let t = setup().await;
    for err in ["", "HTTP 403: You have exceeded a secondary rate limit. Please wait a few minutes before you try again.\n",
                "HTTP 429: Too Many Requests (https://api.github.com/graphql)\n"] {
        std::fs::write(t.gh.join("merge.err"), err).unwrap();
        let e = t.merge().await.unwrap_err();
        let said = if err.is_empty() { "gh failed" } else { err.trim() };
        assert!(e.starts_with("GitHub didn't merge pull request #7 of KADE-1: ") && e.contains(said), "{err:?}: {e}");
        assert!(e.contains("Nothing changed in Hersir") && !e.contains("put it on hold"), "{err:?}: {e}");
        let card = t.task();
        assert_eq!((card.state_name.as_str(), card.pr_state.as_deref(), card.hold.as_deref(), card.hold_kind.as_deref()),
                   ("Review", None, None, None), "{err:?}");
        assert!(t.lead_comments().is_empty(), "no comment: {:?}", t.lead_comments());
    }
    // once GitHub answers again, the same card merges: nothing was left in its way
    std::fs::remove_file(t.gh.join("merge.err")).unwrap();
    let r = t.merge().await.unwrap();
    assert_eq!((r["done"].as_str(), r["card"].as_str()), (Some("merged"), Some("moved to Deploy")), "{r}");
    assert_eq!(t.task().hold, None);
}

#[tokio::test]
async fn a_conflict_github_refuses_reaches_the_projects_coordinator_in_its_next_check_with_githubs_words() {
    // HT-64: the hold makes a held finding of the card in Review, new for KADE's Coordinator, and its check's message says
    // what happened in words
    let t = setup().await;
    gizai_lib::coordinator::after_save(&t.st, &t.st.you_id, &t.project);
    let coordinator = gizai_core::coordinator::of(&t.st.db, &t.project).unwrap().expect("KADE's Coordinator").actor_id;
    let kade1 = |now: i64| -> Vec<core_board::Finding> {
        gizai_lib::board::findings(&t.st, now).unwrap().into_iter().filter(|f| f.task == "KADE-1").collect()
    };
    let before: Vec<(String, String)> = kade1(gizai_core::ids::now_ms()).into_iter().map(|f| (f.kind, f.code)).collect();
    assert_eq!(before, [("review".to_string(), "may_merge".to_string())], "in Review and free: only that it may be merged");
    t.view(|v| { v["mergeable"] = json!("CONFLICTING"); v["mergeStateStatus"] = json!("DIRTY"); });
    t.merge().await.unwrap_err();
    let mine = kade1(gizai_core::ids::now_ms());
    assert_eq!(mine.iter().map(|f| (f.kind.as_str(), f.code.as_str(), f.column.as_str(), f.project_id.as_deref())).collect::<Vec<_>>(),
               [("held", "merge_conflict", "Review", Some(t.project.as_str()))], "{mine:?}");
    assert_eq!(mine[0].reason, "On hold (merge_conflict): GitHub refused the merge: pull request #7 has merge conflicts with main \
                                (GitHub: mergeable CONFLICTING, merge state DIRTY)");
    let new = core_board::new_findings(&t.st.db, &coordinator, &mine).unwrap();
    assert_eq!(new, mine, "new for KADE's Coordinator");
    let prompt = gizai_lib::board::check_prompt(&t.st, &coordinator, &t.project, &mine, &new);
    assert!(prompt.contains("What happened in the last 24 hours (your first check):\n\n- KADE-1 (Review): On hold (merge_conflict): \
                             GitHub refused the merge: pull request #7 has merge conflicts with main"), "{prompt}");
}

#[tokio::test]
async fn refused_when_the_pull_request_is_not_open_a_draft_or_not_into_the_main_branch() {
    let t = setup().await;
    t.view(|v| v["isDraft"] = json!(true));
    let e = t.merge().await.unwrap_err();
    t.refused(&e, "pull request #7 is a draft", "Review");
    t.view(|v| v["baseRefName"] = json!("release/1.0"));
    let e = t.merge().await.unwrap_err();
    t.refused(&e, "pull request #7 goes into release/1.0, not the project's main branch main", "Review");
    t.view(|v| v["isCrossRepository"] = json!(true));
    let e = t.merge().await.unwrap_err();
    t.refused(&e, "isn't from the card's own branch", "Review");
    // no open pull request from the branch
    std::fs::write(t.gh.join("list.json"), list_json("CLOSED", &t.head, &t.branch)).unwrap();
    let e = t.merge().await.unwrap_err();
    t.refused(&e, "there is no open pull request from", "Review");
}

#[tokio::test]
async fn refused_while_a_check_is_still_running_and_says_to_wait() {
    let t = setup().await;
    t.view(|v| {
        v["statusCheckRollup"][1] = job("macos-14", "IN_PROGRESS", Value::Null);
        v["mergeStateStatus"] = json!("UNSTABLE");
    });
    let e = t.merge().await.unwrap_err();
    t.refused(&e, "1 of 4 checks on pull request #7 is still running (CI / macos-14): wait until it has finished", "Review");
    // a queued job and a pending commit status
    t.view(|v| {
        v["statusCheckRollup"][0] = job("ubuntu-24.04", "QUEUED", Value::Null);
        v["statusCheckRollup"][3]["state"] = json!("PENDING");
    });
    let e = t.merge().await.unwrap_err();
    t.refused(&e, "2 of 4 checks on pull request #7 are still running (CI / ubuntu-24.04, ci/legacy)", "Review");
    // no checks at all yet
    t.view(|v| v["statusCheckRollup"] = json!([]));
    let e = t.merge().await.unwrap_err();
    t.refused(&e, "no checks have run on pull request #7 yet", "Review");
}

#[tokio::test]
async fn refused_when_a_check_failed() {
    let t = setup().await;
    t.view(|v| v["statusCheckRollup"][2] = job("windows-latest", "COMPLETED", json!("FAILURE")));
    let e = t.merge().await.unwrap_err();
    t.refused(&e, "1 check on pull request #7 failed: CI / windows-latest", "Review");
    // a failed one wins over one still running; a cancelled job and a failed commit status are failures too
    t.view(|v| {
        v["statusCheckRollup"][0] = job("ubuntu-24.04", "IN_PROGRESS", Value::Null);
        v["statusCheckRollup"][1] = job("macos-14", "COMPLETED", json!("CANCELLED"));
        v["statusCheckRollup"][2] = job("windows-latest", "COMPLETED", json!("TIMED_OUT"));
        v["statusCheckRollup"][3]["state"] = json!("ERROR");
    });
    let e = t.merge().await.unwrap_err();
    t.refused(&e, "3 checks on pull request #7 failed: CI / macos-14, CI / windows-latest, ci/legacy", "Review");
}

#[tokio::test]
async fn refused_while_a_release_card_of_the_project_is_in_deploy() {
    let t = setup().await;
    let team_id = team::list(&t.st.db).unwrap()[0].id.clone();
    let ops = team::add_agent(&t.st.db, &t.st.you_id, &team_id, AgentInput { name: "DevOps Agent".into(), role_key: "devops".into(),
        ..Default::default() }).unwrap();
    let release = tasks::create(&t.st.db, &t.st.you_id, TaskInput { project_id: t.project.clone(), title: "Release Kade v1.2.0".into(),
        state_id: Some(t.col("deploy")), ..Default::default() }).unwrap();
    // a card in Deploy that no devops agent has is no release
    t.merge_ready_check_only().await;
    tasks::update(&t.st.db, &t.st.you_id, &release, TaskPatch { assignee_id: Some(ops.clone()), ..Default::default() }).unwrap();
    let e = t.merge().await.unwrap_err();
    t.refused(&e, "A release is under way: KADE-2 is in Deploy with DevOps Agent", "Review");
    assert!(!t.gh_calls().iter().any(|c| c.starts_with("pr ")), "gh never asked: {:?}", t.gh_calls());
    assert!(t.may_merge_findings().is_empty(), "the board check doesn't offer it during a release");
    // the release is done: it merges
    tasks::move_to(&t.st.db, &t.st.you_id, &release, &t.col("done"), "").unwrap();
    t.merge().await.unwrap();
    assert_eq!(t.task().state_name, "Deploy");
}

impl T {
    /// No release under way: the board's may-merge finding is there for KADE-1 (the tool's own rule, read the same way).
    async fn merge_ready_check_only(&self) {
        assert!(gizai_core::pulls::release_under_way(&self.st.db, &self.project).unwrap().is_none());
        assert!(self.may_merge_findings().contains(&"KADE-1".to_string()));
    }
    /// HT-110: the keys of what the board check run `run` saw.
    fn seen_keys(&self, run: &str) -> Vec<String> {
        let json: Option<String> = self.st.db.read(|c| Ok(c.query_row("SELECT findings_json FROM runs WHERE id=?1", [run], |r| r.get(0))?)).unwrap();
        serde_json::from_str::<Vec<core_board::Seen>>(&json.unwrap_or_default()).unwrap_or_default().into_iter().map(|s| s.key).collect()
    }
    /// HT-110: the keys of the findings that are new for the Coordinator (`lead`) now: what would wake it.
    fn new_keys(&self) -> Vec<String> {
        let all = gizai_lib::board::findings(&self.st, gizai_core::ids::now_ms()).unwrap();
        core_board::new_findings(&self.st.db, &self.lead, &all).unwrap().into_iter().map(|f| f.key()).collect()
    }
    /// HT-110: a board check of the Coordinator saw every finding now, and ended.
    fn saw(&self) {
        std::thread::sleep(std::time::Duration::from_millis(3));
        let all = gizai_lib::board::findings(&self.st, gizai_core::ids::now_ms()).unwrap();
        let run = core_board::create_run(&self.st.db, &self.lead, "S-saw", "/tmp", "/tmp/saw.jsonl", &core_board::seen_of(&all)).unwrap();
        core_board::finish_run(&self.st.db, &run, "succeeded", 1_000, 0, 0, None, Some("Looked.")).unwrap();
    }
    /// HT-110: what the card's activity says of how CI on its pull request ended, oldest first.
    fn ci_notes(&self) -> Vec<String> {
        tasks::activity(&self.st.db, &self.task).unwrap().into_iter()
            .filter(|e| e.diff.get(core_board::CI_ENDED).is_some()).map(|e| e.diff["cleanup"].as_str().unwrap_or_default().to_string()).collect()
    }
    fn may_merge_findings(&self) -> Vec<String> {
        gizai_lib::board::findings(&self.st, gizai_core::ids::now_ms()).unwrap().into_iter()
            .filter(|f| f.kind == "review" && f.code == "may_merge").map(|f| f.task).collect()
    }
}

#[tokio::test]
async fn refused_for_a_bitbucket_project() {
    let t = setup().await;
    let p = projects::get(&t.st.db, &t.project).unwrap();
    projects::update(&t.st.db, &t.st.you_id, &p.id, ProjectInput { name: p.name.clone(), key: p.key.clone(), repo_path: p.repo_path.clone(),
        repo_url: Some("https://bitbucket.org/acme/shop".into()), default_branch: Some("main".into()), ..Default::default() }).unwrap();
    assert!(projects::get(&t.st.db, &t.project).unwrap().lead_may_merge, "the switch is still on");
    let e = t.merge().await.unwrap_err();
    t.refused(&e, "KADE is on Bitbucket: merge_pull_request merges pull requests on GitHub only", "Review");
    assert!(t.gh_calls().is_empty());
    // and the board check doesn't offer it
    assert!(t.may_merge_findings().is_empty());
}

#[tokio::test]
async fn refused_when_the_card_is_on_hold() {
    let t = setup().await;
    tasks::update(&t.st.db, &t.st.you_id, &t.task, TaskPatch { hold: Some("needs_decision".into()), hold_reason: Some("Which date format?".into()),
        ..Default::default() }).unwrap();
    let e = t.merge().await.unwrap_err();
    t.refused(&e, "KADE-1 is on hold (needs_decision: Which date format?)", "Review");
    assert!(t.gh_calls().is_empty());
}

// ---- chat answers and board checks ----

#[tokio::test]
async fn refused_after_an_outside_tool_in_the_same_answer_kept_once_and_the_next_answer_may_merge() {
    let t = setup().await;
    assert!(tools::NOT_AFTER_OUTSIDE.contains(&"merge_pull_request"));
    // HT-46: merging is the project's Coordinator's work: the answer is KADE's Coordinator's, in its own thread
    let (thread, kade) = coordinator(&t);
    gizai_core::chat::add_message(&t.st.db, gizai_core::chat::NewMessage { thread_id: thread.clone(), role: "user".into(),
        author_id: Some(t.st.you_id.clone()), body_md: Some("Look it up in Otus, then merge KADE-1".into()), ..Default::default() }).unwrap();
    // HT-18: the answer is marked, not the chat
    gizai_lib::chat::mark_answer(&t.st, "answer-1", "mcp__otus__search");
    let kept = "merge_pull_request wasn't run: this answer used mcp__otus__search, a tool from outside Hersir. Hersir keeps the call \
        for the user to approve with one click. Tell them in a sentence what it does.";
    let e = tools::call_in_answer(&t.st, &kade, &thread, "answer-1", "merge_pull_request", json!({"task": "KADE-1"})).await.unwrap_err();
    // GA-102: not run, but kept for you to approve with one click
    assert_eq!(e, kept);
    assert_eq!(gizai_lib::pending::list(&t.st, &thread).unwrap().iter().map(|p| p.action.tool.as_str()).collect::<Vec<_>>(), ["merge_pull_request"]);
    // the same call again in that answer is kept too, once
    let e = tools::call_in_answer(&t.st, &kade, &thread, "answer-1", "merge_pull_request", json!({"task": "KADE-1"})).await.unwrap_err();
    assert_eq!(e, kept);
    assert_eq!(gizai_lib::pending::list(&t.st, &thread).unwrap().len(), 1, "the same call that waits already: kept once");
    // and another acting call in that answer waits too
    let e = tools::call_in_answer(&t.st, &kade, &thread, "answer-1", "comment_on_task", json!({"task": "KADE-1", "body_md": "Merging."}))
        .await.unwrap_err();
    assert!(e.starts_with("comment_on_task wasn't run: this answer used mcp__otus__search"), "{e}");
    assert_eq!(gizai_lib::pending::list(&t.st, &thread).unwrap().len(), 2);
    assert!(t.gh_calls().is_empty(), "gh never asked: {:?}", t.gh_calls());
    assert_eq!(t.task().state_name, "Review");
    assert!(t.lead_comments().is_empty() && t.comments_by(&kade).is_empty());
    // HT-18: the next answer in that chat ("ok, merge it", no outside tool) starts clean and may merge (before HT-18 the chat
    // stayed marked and kept it again). Hersir calls it directly here, as no stream shows an unmarked answer's call.
    gizai_core::chat::add_message(&t.st.db, gizai_core::chat::NewMessage { thread_id: thread.clone(), role: "user".into(),
        author_id: Some(t.st.you_id.clone()), body_md: Some("ok, merge it".into()), ..Default::default() }).unwrap();
    assert_eq!(gizai_lib::chat::answer_outside(&t.st, "answer-2"), None);
    tools::call_in(&t.st, &kade, Some(&thread), "merge_pull_request", json!({"task": "KADE-1"})).await.unwrap();
    assert_eq!(t.task().state_name, "Deploy");
}

#[tokio::test]
async fn a_board_check_offers_the_card_and_may_merge_it() {
    let t = setup().await;
    // the finding: a card in Review that QA passed, in a project that lets the Team Lead merge
    let all = gizai_lib::board::findings(&t.st, gizai_core::ids::now_ms()).unwrap();
    let f = all.iter().find(|f| f.kind == "review").expect("a review finding");
    assert_eq!((f.code.as_str(), f.task.as_str(), f.column.as_str(), f.agent.as_deref()), ("may_merge", "KADE-1", "Review", Some("QA Agent")));
    assert!(f.reason.contains("merge_pull_request"), "{}", f.reason);
    let v = tools::call(&t.st, &t.lead, "check_board", json!({})).await.unwrap();
    assert!(v["findings"].as_array().unwrap().iter().any(|f| f["kind"] == "review" && f["why"] == "may_merge" && f["task"] == "KADE-1"), "{v}");
    // a check may merge it
    let run = core_board::create_run(&t.st.db, &t.lead, "S", "/tmp", "/tmp/c.jsonl", &core_board::seen_of(&all)).unwrap();
    let r = tools::call_check(&t.st, &t.lead, &run, "merge_pull_request", json!({"task": "KADE-1"})).await.unwrap();
    assert_eq!((r["done"].as_str(), r["card"].as_str()), (Some("merged"), Some("moved to Deploy")), "{r}");
    assert_eq!(t.task().state_name, "Deploy");
    assert_eq!(t.lead_comments().len(), 1);
    // merged: no finding any more
    assert!(t.may_merge_findings().is_empty());
}

#[tokio::test]
async fn in_a_board_check_a_merge_that_has_to_wait_is_not_offered_again_until_its_checks_end_and_a_failed_one_is_not() {
    // HT-110: a wait no longer takes the finding out of what the check saw (before, the next check a minute later offered it
    // again, until CI ended): the card waits until the PR check sees its checks end, and then it is new once
    let t = setup().await;
    let key = core_board::may_merge_key(&t.task);
    let all = gizai_lib::board::findings(&t.st, gizai_core::ids::now_ms()).unwrap();
    // checks still running: refused, and what the check saw stays as it was
    t.view(|v| v["statusCheckRollup"][0] = job("ubuntu-24.04", "IN_PROGRESS", Value::Null));
    let run = core_board::create_run(&t.st.db, &t.lead, "S", "/tmp", "/tmp/c.jsonl", &core_board::seen_of(&all)).unwrap();
    assert!(t.seen_keys(&run).contains(&key));
    let e = tools::call_check(&t.st, &t.lead, &run, "merge_pull_request", json!({"task": "KADE-1"})).await.unwrap_err();
    assert!(e.contains("still running") && e.contains("Hersir offers it to you again once its checks have ended."), "{e}");
    assert!(!e.contains("Your next board check offers it again"), "{e}");
    assert!(t.seen_keys(&run).contains(&key), "still seen: {:?}", t.seen_keys(&run));
    assert_eq!(t.task().state_name, "Review");
    core_board::finish_run(&t.st.db, &run, "succeeded", 1_000, 0, 0, None, Some("KADE-1 waits for CI")).unwrap();
    // the next heartbeats: nothing new, and the card isn't offered while its checks run
    assert!(t.new_keys().is_empty(), "{:?}", t.new_keys());
    assert!(t.may_merge_findings().is_empty(), "not offered while it waits");
    gizai_lib::pulls::check(&t.st, &t.task).await.unwrap();
    assert!(t.new_keys().is_empty() && t.may_merge_findings().is_empty());
    // the checks end: the card is offered again, once, saying how they ended
    t.view(|_| {});
    gizai_lib::pulls::check(&t.st, &t.task).await.unwrap();
    assert_eq!(t.new_keys(), [key.clone()]);
    assert_eq!(t.ci_notes(), ["saw CI on pull request #7 pass"]);
    t.saw();
    assert!(t.new_keys().is_empty());

    // a failed check: refused, and the finding stays seen (it goes to you in a chat)
    t.view(|v| v["statusCheckRollup"][0] = job("ubuntu-24.04", "COMPLETED", json!("FAILURE")));
    let all = gizai_lib::board::findings(&t.st, gizai_core::ids::now_ms()).unwrap();
    let run2 = core_board::create_run(&t.st.db, &t.lead, "S2", "/tmp", "/tmp/c2.jsonl", &core_board::seen_of(&all)).unwrap();
    let e = tools::call_check(&t.st, &t.lead, &run2, "merge_pull_request", json!({"task": "KADE-1"})).await.unwrap_err();
    assert!(e.contains("failed") && !e.contains("offers it to you again"), "{e}");
    assert!(t.seen_keys(&run2).contains(&key));
    core_board::finish_run(&t.st.db, &run2, "succeeded", 1_000, 0, 0, None, Some("KADE-1 has a failed check: asked Jefsev")).unwrap();
    assert!(!t.new_keys().contains(&key), "no new check for it: {:?}", t.new_keys());
    // outside a check a wait says nothing of an offer
    t.view(|v| v["statusCheckRollup"][0] = job("ubuntu-24.04", "IN_PROGRESS", Value::Null));
    let e = t.merge().await.unwrap_err();
    assert!(!e.contains("offers it"), "{e}");
    assert!(!t.gh_calls().iter().any(|c| c.starts_with("pr merge")));
}

#[tokio::test]
async fn the_board_offers_no_merge_when_a_rule_of_its_own_fails() {
    let t = setup().await;
    assert_eq!(t.may_merge_findings(), ["KADE-1"]);
    t.set_switch(false);
    assert!(t.may_merge_findings().is_empty(), "switch off");
    t.set_switch(true);
    tasks::update(&t.st.db, &t.st.you_id, &t.task, TaskPatch { testing: Some(false), ..Default::default() }).unwrap();
    assert!(t.may_merge_findings().is_empty(), "testing off");
    tasks::update(&t.st.db, &t.st.you_id, &t.task, TaskPatch { testing: Some(true), ..Default::default() }).unwrap();
    let head = t.head.clone();
    t.qa_run("qa_fail", &head);
    assert!(t.may_merge_findings().is_empty(), "latest QA verdict qa_fail");
    t.qa_run("qa_pass", &head);
    assert_eq!(t.may_merge_findings(), ["KADE-1"]);
}

// ---- the switch: off by default, only a person sets it ----

#[tokio::test]
async fn the_switch_is_off_by_default_and_only_a_person_sets_it_update_project_cannot() {
    let tmp = real_tempdir();
    let st = gizai_lib::test_state(tmp.path());
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let lead = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Team Lead".into(), role_key: "lead".into(),
        chat_enabled: Some(true), ..Default::default() }).unwrap();
    let id = projects::create(&st.db, &st.you_id, ProjectInput { name: "Kade portal".into(), key: "KADE".into(), ..Default::default() }).unwrap();
    assert!(!projects::get(&st.db, &id).unwrap().lead_may_merge, "off by default");
    let get = tools::call(&st, &lead, "get_project", json!({"project": "KADE"})).await.unwrap();
    assert_eq!(get["project"]["team_lead_may_merge"], false, "{get}");
    // the Team Lead's tools can't switch it, under any name, on or off
    for (k, v) in [("lead_may_merge", json!(true)), ("team_lead_may_merge", json!(true)), ("leadMayMerge", json!(true)), ("may_merge", json!(true)),
                   ("lead_may_merge", json!(false))] {
        let e = tools::call(&st, &lead, "update_project", json!({"project": "KADE", k: v})).await.unwrap_err();
        assert!(e.contains("Chief may merge can't be switched from chat") && e.contains("Nothing changed"), "{k}: {e}");
        let e = tools::call(&st, &lead, "create_project", json!({"name": "Shop", "key": "SHOP", k: v})).await.unwrap_err();
        assert!(e.contains("Chief may merge can't be switched from chat"), "{k}: {e}");
    }
    assert!(!projects::get(&st.db, &id).unwrap().lead_may_merge);
    assert!(projects::list(&st.db).unwrap().iter().all(|p| p.key != "SHOP"), "no project made");
    // nor can an agent through Gizai's core
    let e = projects::update(&st.db, &lead, &id, ProjectInput { name: "Kade portal".into(), key: "KADE".into(), lead_may_merge: Some(true),
        ..Default::default() }).unwrap_err().to_string();
    assert!(e.contains("switched only by a person"), "{e}");
    let e = projects::create(&st.db, &lead, ProjectInput { name: "Shop".into(), key: "SHOP".into(), lead_may_merge: Some(true), ..Default::default() })
        .unwrap_err().to_string();
    assert!(e.contains("switched only by a person"), "{e}");
    assert!(!projects::get(&st.db, &id).unwrap().lead_may_merge);
    // you switch it on in the app
    projects::update(&st.db, &st.you_id, &id, ProjectInput { name: "Kade portal".into(), key: "KADE".into(), lead_may_merge: Some(true),
        ..Default::default() }).unwrap();
    assert!(projects::get(&st.db, &id).unwrap().lead_may_merge);
    // the Team Lead's other changes keep it as it is, and can't switch it off either
    tools::call(&st, &lead, "update_project", json!({"project": "KADE", "goal_md": "Ship the portal"})).await.unwrap();
    let p = projects::get(&st.db, &id).unwrap();
    assert_eq!((p.lead_may_merge, p.goal_md.as_deref()), (true, Some("Ship the portal")));
    let e = tools::call(&st, &lead, "update_project", json!({"project": "KADE", "lead_may_merge": false})).await.unwrap_err();
    assert!(e.contains("can't be switched from chat"), "{e}");
    assert!(projects::get(&st.db, &id).unwrap().lead_may_merge);
    let get = tools::call(&st, &lead, "get_project", json!({"project": "KADE"})).await.unwrap();
    assert_eq!(get["project"]["team_lead_may_merge"], true, "{get}");
    // and you switch it off again
    projects::update(&st.db, &st.you_id, &id, ProjectInput { name: "Kade portal".into(), key: "KADE".into(), lead_may_merge: Some(false),
        ..Default::default() }).unwrap();
    assert!(!projects::get(&st.db, &id).unwrap().lead_may_merge);
}

#[test]
fn the_lead_role_template_and_the_tool_describe_the_rules() {
    // HT-46: the lean Chief hands a project's work on; merging is its Coordinator's, whose template names the tool
    let lead = gizai_core::seed::role_template("lead");
    assert!(lead.contains("Releases and deploys stay the user's"), "{lead}");
    assert!(!lead.contains("merge_pull_request"), "{lead}");
    let coordinator = gizai_core::seed::role_template("coordinator");
    for part in ["merge with merge_pull_request where the project allows it", "Never work around a refusal"] {
        assert!(coordinator.contains(part), "{part:?} in the Coordinator's template");
    }
    let tool = tools::catalog().into_iter().find(|d| d.name == "merge_pull_request").expect("the tool is in the catalog");
    // the description is short (tools_test caps it); the rules in full are in the lead's template and the docs
    assert!(!tool.read_only);
    assert!(tool.description.contains("qa_pass"), "{}", tool.description);
    let docs = include_str!("../../../docs/agent-tools.md");
    for part in ["## The Chief merges pull requests", "merge_pull_request", "Chief may merge", "--merge --match-head-commit",
                 "A Bitbucket project is refused", "No release is under way", "Not after an outside tool"] {
        assert!(docs.contains(part), "{part:?} in docs/agent-tools.md");
    }
}

// ---- GA-102: a merge kept after an outside tool, approved with one click ----

/// A chat where you asked for the merge, whose answer used mcp__otus__search and then tried merge_pull_request: the call
/// is kept for you (HT-18: the answer is marked, not the chat). Returns the chat and the kept call.
async fn kept_merge(t: &T) -> (String, String) {
    // HT-46: merging is the project's Coordinator's work: the answer is KADE's Coordinator's, in its own thread
    let (thread, kade) = coordinator(t);
    gizai_core::chat::add_message(&t.st.db, gizai_core::chat::NewMessage { thread_id: thread.clone(), role: "user".into(),
        author_id: Some(t.st.you_id.clone()), body_md: Some("Look it up in Otus, then merge KADE-1".into()), ..Default::default() }).unwrap();
    gizai_lib::chat::mark_answer(&t.st, "kept-merge", "mcp__otus__search");
    tools::call_in_answer(&t.st, &kade, &thread, "kept-merge", "merge_pull_request", json!({"task": "KADE-1"})).await.unwrap_err();
    let kept = gizai_lib::pending::list(&t.st, &thread).unwrap();
    assert_eq!(kept.len(), 1, "{kept:?}");
    (thread, kept[0].action.id.clone())
}

/// HT-46: KADE's Coordinator's own thread, and the Coordinator. A decision on the last call that waited there may start its
/// turn (HT-45), so Hersir runs the fake Claude Code from then on, never the real one.
fn coordinator(t: &T) -> (String, String) {
    settings::set(&t.st.db, "claude_bin", &FAKE.to_string()).unwrap();
    let thread = main_chat::coordinator_thread(&t.st, "KADE");
    let kade = main_chat::actor_in(&t.st, &thread, &t.lead);
    (thread, kade)
}


/// Gizai's notes in a chat (HT-18: a tool from outside Hersir adds none any more).
fn chat_notes(t: &T, thread: &str) -> Vec<String> {
    gizai_core::chat::messages(&t.st.db, thread).unwrap().into_iter().filter(|m| m.role == "system")
        .map(|m| m.body_md.unwrap_or_default()).collect()
}

/// The refusal a merge of KADE-1 gets in a chat answer without an outside tool, as things are now.
async fn usual_refusal(t: &T) -> String {
    let other = gizai_core::chat::create_thread(&t.st.db, &t.st.you_id, &t.lead, "Merge KADE-1 please").unwrap();
    tools::call_in(&t.st, &t.lead, Some(&other), "merge_pull_request", json!({"task": "KADE-1"})).await.unwrap_err()
}

#[tokio::test]
async fn a_kept_merge_shows_the_card_and_its_pull_request() {
    let t = setup().await;
    gizai_core::pulls::record(&t.st.db, None, &t.task, &format!("{LINK}/pull/7"), "open", false).unwrap();
    let (thread, _) = kept_merge(&t).await;
    let v = serde_json::to_value(&gizai_lib::pending::list(&t.st, &thread).unwrap()[0]).unwrap();
    assert_eq!(v["preview"]["line"], "Merge KADE-1's pull request", "{v}");
    let fields: Vec<(String, String)> = v["preview"]["fields"].as_array().unwrap().iter()
        .map(|f| (f["label"].as_str().unwrap().to_string(), f["value"].as_str().unwrap().to_string())).collect();
    assert_eq!(fields[0].0, "Card");
    assert!(fields[0].1.starts_with("KADE-1 "), "{fields:?}");
    assert!(fields.contains(&("Column".into(), "Review".into())), "{fields:?}");
    assert!(fields.contains(&("Pull request".into(), format!("{LINK}/pull/7 (open)"))), "{fields:?}");
    assert!(t.gh_calls().is_empty(), "looking at it asks gh nothing");
}

#[tokio::test]
async fn approving_a_kept_merge_without_a_qa_pass_is_refused_as_ever_and_merges_nothing() {
    let t = setup_with(None).await;
    let (thread, id) = kept_merge(&t).await;
    let a = gizai_lib::pending::approve(&t.st, &id).await.unwrap();
    let usual = usual_refusal(&t).await;
    t.refused(&usual, "QA hasn't passed KADE-1: it has no QA verdict", "Review");
    let said = format!("Approved: merge KADE-1's pull request. It failed: {}", usual.trim_end_matches('.'));
    assert_eq!((a.status.as_str(), a.result_md.as_deref()), ("failed", Some(said.as_str())), "the usual refusal");
    // HT-45: in a Coordinator's thread your last decision goes on to the Coordinator: no closing note of the Chief's (GA-154)
    assert_eq!(chat_notes(&t, &thread), [said.as_str()]);
    assert!(t.gh_calls().is_empty(), "gh never asked: {:?}", t.gh_calls());
    assert_eq!(t.task().state_name, "Review");
    // it doesn't run again
    assert_eq!(gizai_lib::pending::approve(&t.st, &id).await.unwrap_err(), "It was approved already, so it doesn't run again.");
    assert!(gizai_lib::pending::list(&t.st, &thread).unwrap().is_empty());
}

#[tokio::test]
async fn approving_a_kept_merge_with_the_projects_switch_off_is_refused_and_merges_nothing() {
    let t = setup().await;
    let (thread, id) = kept_merge(&t).await;
    t.set_switch(false);
    let a = gizai_lib::pending::approve(&t.st, &id).await.unwrap();
    assert_eq!(a.status, "failed");
    let said = a.result_md.unwrap();
    assert!(said.starts_with("Approved: merge KADE-1's pull request. It failed: ")
            && said.contains("KADE doesn't let you merge: its Chief may merge switch is off"), "{said}");
    assert_eq!(chat_notes(&t, &thread), [said.as_str()]);
    assert!(!t.gh_calls().iter().any(|c| c.starts_with("pr merge")), "{:?}", t.gh_calls());
    assert_eq!(t.task().state_name, "Review");
}

#[tokio::test]
async fn approving_a_kept_merge_that_meets_every_rule_merges_it_once() {
    let t = setup().await;
    let (thread, id) = kept_merge(&t).await;
    assert!(t.gh_calls().is_empty(), "nothing merged before you approve");
    // a double click: both approvals at once, one runs
    let (a, b) = tokio::join!(gizai_lib::pending::approve(&t.st, &id), gizai_lib::pending::approve(&t.st, &id));
    let (ok, refused) = match (a, b) { (Ok(a), Err(e)) | (Err(e), Ok(a)) => (a, e), other => panic!("one approval runs: {other:?}") };
    assert!(refused == "It is being approved already." || refused == "It was approved already, so it doesn't run again.", "{refused}");
    assert_eq!(ok.status, "approved");
    assert_eq!(ok.result_md.as_deref(), Some("Approved: merge KADE-1's pull request. Merged pull request #7. The card moved to Deploy."));
    assert_eq!(t.gh_calls().iter().filter(|c| c.starts_with("pr merge")).count(), 1, "{:?}", t.gh_calls());
    assert_eq!(t.task().state_name, "Deploy");
    let kade = main_chat::actor_in(&t.st, &thread, &t.lead);
    assert_eq!(t.comments_by(&kade).len(), 1, "KADE's Coordinator's comment, once");
    assert_eq!(chat_notes(&t, &thread), ["Approved: merge KADE-1's pull request. Merged pull request #7. The card moved to Deploy."],
               "one note for the double click");
    // Approve all over it runs nothing more
    assert!(gizai_lib::pending::approve_all(&t.st, &[id]).await.is_err());
    assert_eq!(t.gh_calls().iter().filter(|c| c.starts_with("pr merge")).count(), 1);
}

/// A temp folder by its real path, the way git and Gizai report it: on macOS /var/folders is /private/var/folders.
fn real_tempdir() -> tempfile::TempDir {
    let base = std::env::temp_dir().canonicalize().unwrap();
    tempfile::tempdir_in(base).unwrap()
}

// ---- HT-110: CI running wakes no one; its end wakes the Coordinator once ----

/// HT-110: the check's message for what is new for the Coordinator now (`board::check_prompt`).
fn prompt_now(t: &T) -> String {
    let all = gizai_lib::board::findings(&t.st, gizai_core::ids::now_ms()).unwrap();
    let new = core_board::new_findings(&t.st.db, &t.lead, &all).unwrap();
    gizai_lib::board::check_prompt(&t.st, &t.lead, &t.project, &all, &new)
}

#[tokio::test]
async fn ht110_while_ci_runs_a_qa_passed_card_wakes_no_one_and_when_it_ends_it_wakes_the_coordinator_once_saying_how() {
    let t = setup().await;
    let key = core_board::may_merge_key(&t.task);
    // the Coordinator's check saw the card offered (Hersir doesn't know its checks yet: offered as before HT-110)
    assert_eq!(t.new_keys(), [key.clone()]);
    t.saw();
    assert!(t.new_keys().is_empty());
    // CI runs on pull request #7: the PR check follows it, and the card isn't offered while it runs, look after look
    t.view(|v| v["statusCheckRollup"][1] = job("macos-14", "IN_PROGRESS", Value::Null));
    for _ in 0..3 {
        gizai_lib::pulls::check(&t.st, &t.task).await.unwrap();
        assert!(t.may_merge_findings().is_empty(), "not offered while CI runs");
        assert!(t.new_keys().is_empty(), "{:?}", t.new_keys());
    }
    let ci = gizai_lib::pulls::ci_states(&t.st);
    assert_eq!(ci.get(&t.task).map(|c| (c.number, c.running, c.ended.clone())), Some((7, true, None)), "{ci:?}");
    assert!(t.ci_notes().is_empty());
    // CI ends, passed: the card's activity says so, as Hersir, and the card is new for the Coordinator, once
    t.view(|_| {});
    gizai_lib::pulls::check(&t.st, &t.task).await.unwrap();
    assert_eq!(t.ci_notes(), ["saw CI on pull request #7 pass"]);
    let note = tasks::activity(&t.st.db, &t.task).unwrap().into_iter().find(|e| e.diff.get(core_board::CI_ENDED).is_some()).unwrap();
    assert_eq!(note.diff[core_board::CI_ENDED], json!({"result": "passed", "checks": []}));
    assert_eq!(note.diff["pullRequest"], format!("{LINK}/pull/7"));
    assert_eq!(t.new_keys(), [key.clone()]);
    let f = gizai_lib::board::findings(&t.st, gizai_core::ids::now_ms()).unwrap().into_iter().find(|f| f.key() == key).unwrap();
    assert_eq!(f.reason, "QA passed it, CI on pull request #7 passed, and its project lets you merge: merge_pull_request merges its pull request");
    // the check's message starts with what changed, says how CI ended, and that the rest is as it was
    let p = prompt_now(&t);
    assert!(p.contains("What happened since your last check (") && p.contains(&format!("- KADE-1 (Review): {}", f.reason)), "{p}");
    assert!(p.contains("Everything else on the board is as it was at your last check: you don't need to read the whole board again."), "{p}");
    assert_eq!(p.matches("CI on pull request #7 passed").count(), 2, "the line and the finding, not the event again: {p}");
    t.saw();
    // a second look with nothing new: nothing noted again, nothing new
    for _ in 0..2 {
        gizai_lib::pulls::check(&t.st, &t.task).await.unwrap();
        assert_eq!(t.ci_notes().len(), 1);
        assert!(t.new_keys().is_empty(), "{:?}", t.new_keys());
    }
    // and the Coordinator may merge it now
    let r = t.merge().await.unwrap();
    assert_eq!(r["done"], "merged", "{r}");
}

#[tokio::test]
async fn ht110_failed_or_cancelled_ci_counts_as_ended_and_wakes_it_once_and_a_rerun_waits_again() {
    let t = setup().await;
    let key = core_board::may_merge_key(&t.task);
    t.saw();
    t.view(|v| v["statusCheckRollup"][0] = job("ubuntu-24.04", "IN_PROGRESS", Value::Null));
    gizai_lib::pulls::check(&t.st, &t.task).await.unwrap();
    assert!(t.new_keys().is_empty() && t.may_merge_findings().is_empty());
    // a job failed: woken once, with the failed job's name
    t.view(|v| v["statusCheckRollup"][0] = job("ubuntu-24.04", "COMPLETED", json!("FAILURE")));
    gizai_lib::pulls::check(&t.st, &t.task).await.unwrap();
    assert_eq!(t.ci_notes(), ["saw CI on pull request #7 fail: CI / ubuntu-24.04"]);
    assert_eq!(t.new_keys(), [key.clone()]);
    let p = prompt_now(&t);
    assert!(p.contains("- KADE-1 (Review): QA passed it, but CI on pull request #7 failed: CI / ubuntu-24.04: merge_pull_request merges it \
                        only once every check on it passed"), "{p}");
    t.saw();
    gizai_lib::pulls::check(&t.st, &t.task).await.unwrap();
    assert!(t.new_keys().is_empty(), "once: {:?}", t.new_keys());
    // a re-run: it waits again while it runs
    t.view(|v| v["statusCheckRollup"][0] = job("ubuntu-24.04", "QUEUED", Value::Null));
    gizai_lib::pulls::check(&t.st, &t.task).await.unwrap();
    assert!(t.new_keys().is_empty() && t.may_merge_findings().is_empty());
    // it ends with a job cancelled (no runner picked it up), the rest passed: that counts as ended, and wakes it once
    t.view(|v| v["statusCheckRollup"][1] = job("macos-14", "COMPLETED", json!("CANCELLED")));
    gizai_lib::pulls::check(&t.st, &t.task).await.unwrap();
    assert_eq!(t.ci_notes(), ["saw CI on pull request #7 fail: CI / ubuntu-24.04",
                              "saw CI on pull request #7 end with a cancelled check: CI / macos-14"]);
    assert_eq!(t.new_keys(), [key.clone()]);
    let f = gizai_lib::board::findings(&t.st, gizai_core::ids::now_ms()).unwrap().into_iter().find(|f| f.key() == key).unwrap();
    assert_eq!(f.reason, "QA passed it, but CI on pull request #7 was cancelled: CI / macos-14: merge_pull_request merges it only once every \
                          check on it passed");
    t.saw();
    gizai_lib::pulls::check(&t.st, &t.task).await.unwrap();
    assert!(t.new_keys().is_empty(), "once: {:?}", t.new_keys());
    assert_eq!(t.ci_notes().len(), 2);
}

#[tokio::test]
async fn ht110_without_checks_a_card_waits_ten_minutes_at_most_an_old_look_counts_as_unknown_and_a_first_look_notes_nothing() {
    let t = setup().await;
    // the first look after Hersir started sees the checks ended: it notes nothing (it doesn't know what came before), and the
    // card is offered, saying how they ended
    gizai_lib::pulls::check(&t.st, &t.task).await.unwrap();
    assert!(t.ci_notes().is_empty());
    let ci = gizai_lib::pulls::ci_states(&t.st);
    assert_eq!(ci[&t.task].ended.as_ref().map(|e| e.result.as_str()), Some("passed"));
    assert_eq!(t.may_merge_findings(), ["KADE-1"]);
    // a look older than 30 minutes counts as none: offered as before
    let later = std::time::Instant::now() + std::time::Duration::from_secs(31 * 60);
    assert!(gizai_lib::pulls::ci_states_at(&t.st, later).is_empty());
    // no checks yet: the card waits, for 10 minutes at the most (a repository without CI is offered as before)
    t.view(|v| v["statusCheckRollup"] = json!([]));
    gizai_lib::pulls::check(&t.st, &t.task).await.unwrap();
    assert!(gizai_lib::pulls::ci_states(&t.st)[&t.task].running);
    assert!(t.may_merge_findings().is_empty());
    let at = |min: u64| gizai_lib::pulls::ci_states_at(&t.st, std::time::Instant::now() + std::time::Duration::from_secs(min * 60));
    assert!(at(9)[&t.task].running);
    assert!(!at(11)[&t.task].running, "{:?}", at(11));
    // every check passed but GitHub is still working out whether it can merge: settling too
    t.view(|v| v["mergeable"] = json!("UNKNOWN"));
    gizai_lib::pulls::check(&t.st, &t.task).await.unwrap();
    assert!(gizai_lib::pulls::ci_states(&t.st)[&t.task].running);
    // a failed check ends it whatever GitHub says of a merge
    t.view(|v| { v["mergeable"] = json!("UNKNOWN"); v["statusCheckRollup"][2] = job("windows-latest", "COMPLETED", json!("FAILURE")); });
    gizai_lib::pulls::check(&t.st, &t.task).await.unwrap();
    assert!(!gizai_lib::pulls::ci_states(&t.st)[&t.task].running);
    assert_eq!(t.ci_notes(), ["saw CI on pull request #7 fail: CI / windows-latest"]);
}

#[tokio::test]
async fn ht110_the_pr_check_follows_ci_only_on_cards_their_coordinator_may_merge() {
    let t = setup().await;
    t.set_switch(false);
    t.view(|v| v["statusCheckRollup"][0] = job("ubuntu-24.04", "IN_PROGRESS", Value::Null));
    gizai_lib::pulls::check(&t.st, &t.task).await.unwrap();
    assert!(gizai_lib::pulls::ci_states(&t.st).is_empty());
    assert!(!t.gh_calls().iter().any(|c| c.starts_with("pr view")), "no gh pr view: {:?}", t.gh_calls());
}

#[tokio::test]
async fn ht110_a_pull_request_closed_on_github_wakes_the_coordinator_once_and_its_message_says_so() {
    let t = setup().await;
    t.saw();
    std::fs::write(t.gh.join("list.json"), list_json("CLOSED", &t.head, &t.branch)).unwrap();
    t.view(|v| v["state"] = json!("CLOSED"));
    gizai_lib::pulls::check(&t.st, &t.task).await.unwrap();
    assert_eq!(t.task().pr_state.as_deref(), Some("closed"));
    let new = t.new_keys();
    assert_eq!(new.len(), 1, "{new:?}");
    let p = prompt_now(&t);
    assert!(p.contains("- KADE-1: pull request #7 was closed without a merge"), "{p}");
    t.saw();
    gizai_lib::pulls::check(&t.st, &t.task).await.unwrap();
    assert!(t.new_keys().is_empty(), "once: {:?}", t.new_keys());
}


#[tokio::test]
async fn ht110_the_pr_checks_rounds_follow_running_ci_although_nothing_moved_in_git_and_note_its_end_once() {
    let t = setup().await;
    let key = core_board::may_merge_key(&t.task);
    t.saw();
    let t0 = std::time::Instant::now();
    t.view(|v| v["statusCheckRollup"][0] = job("ubuntu-24.04", "IN_PROGRESS", Value::Null));
    gizai_lib::pulls::check_all_at(&t.st, t0).await;
    assert!(gizai_lib::pulls::ci_states(&t.st)[&t.task].running);
    assert!(t.new_keys().is_empty() && t.may_merge_findings().is_empty());
    // a minute on: nothing moved in git (no push, no merge), but the checks that ran get their look
    let views = |t: &T| t.gh_calls().iter().filter(|c| c.starts_with("pr view")).count();
    let n = views(&t);
    t.view(|_| {});
    gizai_lib::pulls::check_all_at(&t.st, t0 + std::time::Duration::from_secs(60)).await;
    assert_eq!(views(&t), n + 1, "{:?}", t.gh_calls());
    assert_eq!(t.ci_notes(), ["saw CI on pull request #7 pass"]);
    assert_eq!(t.new_keys(), [key]);
    t.saw();
    // ended: a round where nothing moved asks gh nothing more about it
    gizai_lib::pulls::check_all_at(&t.st, t0 + std::time::Duration::from_secs(120)).await;
    assert_eq!(views(&t), n + 1, "{:?}", t.gh_calls());
    assert!(t.new_keys().is_empty());
}

// ---- HT-110, QA's second round: CI that has run for 2 hours on a QA-passed card gets one quiet safety check ----

#[tokio::test(flavor = "multi_thread")]
async fn ht110_ci_running_for_2_hours_on_a_qa_passed_card_gets_one_quiet_safety_check_and_not_before() {
    let mut t = setup().await;
    // the board checks run the fake Claude Code for chats, with Hersir's MCP helper
    t.st.mcp_shim = Some(crate::ht64_board_watch_test::shim());
    let chat_fake = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat.py");
    settings::set(&t.st.db, "claude_bin", &chat_fake.to_string()).unwrap();
    let _server = gizai_lib::mcp::start(&t.st).unwrap();
    // agents may work again (setup paused them, and a pause stops every board check); KADE-1 is the only card
    settings::set(&t.st.db, "agents_paused", &false).unwrap();
    let calls = |t: &T| std::fs::read_to_string(t.st.data_dir.join("chat/fake-calls.jsonl")).unwrap_or_default().lines().count();
    let checks = |t: &T| -> i64 {
        t.st.db.read(|c| Ok(c.query_row("SELECT COUNT(*) FROM runs WHERE trigger='board_check'", [], |r| r.get(0))?)).unwrap()
    };
    let beat = |now: i64| { let st = &t.st; async move {
        let mut out = vec![];
        for h in gizai_lib::board::tick_all(st, now).await {
            out.push(tokio::time::timeout(std::time::Duration::from_secs(30), h).await.expect("the check finished").unwrap());
        }
        out
    }};
    // CI starts on pull request #7 (a macOS job waits for a runner): the PR check follows it, and the card isn't offered
    t.view(|v| v["statusCheckRollup"][1] = job("macos-15", "QUEUED", Value::Null));
    gizai_lib::pulls::check(&t.st, &t.task).await.unwrap();
    let t0 = gizai_core::ids::now_ms();
    let since = gizai_lib::pulls::ci_states(&t.st)[&t.task].running_since.expect("since when CI runs");
    assert!((since - t0).abs() < 5_000, "{since} {t0}");
    const MIN: i64 = 60_000;
    // nothing wakes the Coordinator while CI runs, for 2 hours
    for m in [2, 30, 60, 119] {
        assert!(beat(t0 + m * MIN).await.is_empty(), "{m} min");
        let cx = gizai_lib::board::context(&t.st, t0 + m * MIN);
        assert!(core_board::long_ci(&t.st.db, &cx).unwrap().is_empty(), "{m} min");
    }
    assert_eq!((checks(&t), calls(&t)), (0, 0), "nothing spent");
    // 2 hours on: one quiet safety check, which names the card and says saying nothing is fine
    let cx = gizai_lib::board::context(&t.st, t0 + 120 * MIN);
    let long = core_board::long_ci(&t.st.db, &cx).unwrap();
    assert_eq!(long.iter().map(|c| (c.task.as_str(), c.number)).collect::<Vec<_>>(), [("KADE-1", 7)]);
    let s = beat(t0 + 120 * MIN).await;
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!((checks(&t), calls(&t)), (1, 1));
    let coordinator = gizai_core::coordinator::of(&t.st.db, &t.project).unwrap().expect("KADE's Coordinator");
    let run = core_runs::list_for_agent(&t.st.db, &coordinator.actor_id, 10).unwrap().into_iter().find(|r| r.trigger == "board_check")
        .expect("by KADE's Coordinator");
    assert_ne!(run.agent_id, t.lead, "not the Chief");
    let thread = gizai_core::coordinator::thread_id(&t.st.db, &t.project).unwrap().expect("its thread");
    let request = gizai_core::chat::messages(&t.st.db, &thread).unwrap().into_iter().filter(|m| m.role == "user").last()
        .and_then(|m| m.body_md).unwrap_or_default();
    assert!(request.starts_with("Safety check of KADE, ") && request.ends_with(": no check yet, CI still runs on KADE-1 after 2 h."), "{request}");
    let call: Value = serde_json::from_str(std::fs::read_to_string(t.st.data_dir.join("chat/fake-calls.jsonl")).unwrap().lines().last().unwrap()).unwrap();
    let prompt = call["prompt"].as_str().unwrap();
    assert!(prompt.starts_with("Safety check, ") && prompt.contains("CI on 1 card(s) QA passed has run for 2 h or longer"), "{prompt}");
    // the prompt reads the wall clock for how long (the beat's time here lies 2 hours ahead of it)
    assert!(prompt.contains("- KADE-1 (Review): QA passed it, but CI on pull request #7 has run for ")
            && prompt.contains(" and hasn't ended (a job may still wait for a runner)"), "{prompt}");
    assert_eq!(long[0].line(t0 + 120 * MIN),
               "KADE-1 (Review): QA passed it, but CI on pull request #7 has run for 2 h and hasn't ended (a job may still wait for a runner)");
    assert!(prompt.contains("saying nothing is fine") && !prompt.contains("The open findings:"), "{prompt}");
    // once per quiet spell: no second safety check while CI still runs
    gizai_lib::pulls::check(&t.st, &t.task).await.unwrap();
    for m in [121, 240, 600] {
        assert!(beat(t0 + m * MIN).await.is_empty(), "{m} min");
    }
    assert_eq!(checks(&t), 1);
    // CI ends (GitHub cancelled the job no runner took): that wakes the Coordinator once, as an ordinary check
    t.view(|v| v["statusCheckRollup"][1] = job("macos-15", "COMPLETED", json!("CANCELLED")));
    gizai_lib::pulls::check(&t.st, &t.task).await.unwrap();
    let cx = gizai_lib::board::context(&t.st, t0 + 600 * MIN);
    assert!(core_board::long_ci(&t.st.db, &cx).unwrap().is_empty(), "ended");
    let s = beat(gizai_core::ids::now_ms() + 2 * MIN).await;
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(checks(&t), 2);
    let request = gizai_core::chat::messages(&t.st.db, &thread).unwrap().into_iter().filter(|m| m.role == "user").last()
        .and_then(|m| m.body_md).unwrap_or_default();
    assert!(request.starts_with("Board check of KADE, ") && request.contains("KADE-1"), "{request}");
    assert!(beat(gizai_core::ids::now_ms() + 4 * MIN).await.is_empty(), "once");
}

#[tokio::test]
async fn ht110_no_safety_check_for_running_ci_when_the_coordinator_had_a_check_in_the_last_2_hours_and_none_for_a_card_it_may_not_merge() {
    use gizai_core::board::{safety_due_for_ci, SAFETY_CHECK_MS};
    let now = 1_000_000_000_000;
    assert!(safety_due_for_ci(None, now), "no check yet: CI running is no finding, so its first check is a safety check");
    assert!(!safety_due_for_ci(Some((now - SAFETY_CHECK_MS + 60_000, false)), now));
    assert!(safety_due_for_ci(Some((now - SAFETY_CHECK_MS, false)), now));
    assert!(!safety_due_for_ci(Some((now - 10 * SAFETY_CHECK_MS, true)), now), "the last one was a safety check");
    // a card its Coordinator may not merge: the PR check doesn't follow its CI, so it never counts as long
    let t = setup().await;
    t.set_switch(false);
    t.view(|v| v["statusCheckRollup"][1] = job("macos-15", "QUEUED", Value::Null));
    gizai_lib::pulls::check(&t.st, &t.task).await.unwrap();
    let cx = gizai_lib::board::context(&t.st, gizai_core::ids::now_ms() + 3 * SAFETY_CHECK_MS);
    assert!(core_board::long_ci(&t.st.db, &cx).unwrap().is_empty());
}
