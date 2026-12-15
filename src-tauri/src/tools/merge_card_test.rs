//! HT-26 QA: Merge on a card in Review beside the chat (`merge_card`, the Card tab's Merge button), end to end with a fake
//! gh and "GitHub" as local bare repositories, as `tests/it/lead_merge_test.rs` does for the Chief's merge_pull_request.
//! `merge_card` is `pub(crate)`, so the integration tests can't reach it: these tests live in the crate, test builds only.
//! - A card that meets every rule is merged with a merge commit at the commit QA passed, and moves on to Deploy with its
//!   worktree cleaned up, as the Chief's merge does; the comment and the activity are yours, and no notification says the
//!   Chief merged it. The Chief may merge switch doesn't count: you pressed Merge.
//! - A pull request with a failed check is refused with the reason, and so are the other rules (conflicts, a check still
//!   running, not in Review, QA's latest verdict a fail, Bitbucket, GitHub's own refusal): nothing merges, nothing moves,
//!   no comment, and the words are for you, not the Chief's ("don't work around this").
//! - HT-64: GitHub's own refusal (a conflict, or `gh pr merge` failing with GitHub's answer) puts the card on hold with
//!   GitHub's words (`merge_conflict` for a conflict, else `blocked`); no answer from GitHub still changes nothing.
#![cfg(unix)]
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use gizai_core::model::*;
use gizai_core::{comments, projects, runs as core_runs, settings, tasks, team};
use serde_json::{Value, json};

use super::merge_card;
use crate::AppState;
use crate::notifications::{Desktop as Shown, Notice};

use fake::CLAUDE as FAKE;
const LINK: &str = "https://github.com/acme/shop";

fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git").args(args).current_dir(dir).output().unwrap();
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8(o.stdout).unwrap().trim().to_string()
}

/// "GitHub" (a bare repository under tmp/github) and the project's local clone of https://github.com/acme/shop, which can
/// reach nothing but local files.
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

/// A fake gh, as lead_merge_test.rs's: each call's arguments go to dir/gh-args; `pr list` answers with dir/list.json,
/// `pr view` with dir/view.json; `pr merge` fails with dir/merge.err, else dir/merged.json becomes the list.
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

fn list_json(state: &str, head: &str, branch: &str) -> String {
    json!([{"number": 7, "url": format!("{LINK}/pull/7"), "state": state, "isDraft": false, "headRefName": branch, "headRefOid": head}]).to_string()
}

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
    branch: String,
    head: String,
    gh: PathBuf,
    shown: Arc<Mutex<Vec<Notice>>>,
    _tmp: tempfile::TempDir,
}

/// Card KADE-1 of project KADE (linked to https://github.com/acme/shop) after an agent's run (its worktree and branch, one
/// commit, pushed), in Review with testing on, and QA passed the branch's latest commit. gh is the fake: pull request #7
/// is open, mergeable, and its three CI jobs and a commit status succeeded. A Chief (Chat on) and a QA Agent; agents
/// paused. `lead_may_merge`: the project's Chief may merge switch.
async fn setup(lead_may_merge: bool) -> T {
    let tmp = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let mut st = crate::test_state(tmp.path());
    let shown: Arc<Mutex<Vec<Notice>>> = Arc::default();
    let s2 = shown.clone();
    st.desktop = Shown { show: Arc::new(move |n| s2.lock().unwrap().push(n)), away: Arc::new(|| false) };
    let local = github(tmp.path());
    let task = crate::test_task(&st, local.to_str().unwrap(), "backend");
    let project = projects::list(&st.db).unwrap().into_iter().find(|p| p.key == "KADE").unwrap();
    projects::update(&st.db, &st.you_id, &project.id, ProjectInput { name: project.name.clone(), key: project.key.clone(),
        repo_path: project.repo_path.clone(), repo_url: Some(LINK.into()), default_branch: Some("main".into()), lead_may_merge: Some(lead_may_merge),
        ..Default::default() }).unwrap();
    let gh = tmp.path().join("gh");
    settings::set(&st.db, "gh_bin", &fake_gh(&gh).to_string_lossy().to_string()).unwrap();
    crate::runs::run_once(&st, &task, None, Some(FAKE.into())).await.unwrap();
    let run = core_runs::list_for_task(&st.db, &task).unwrap().remove(0);
    let (wt, branch) = (PathBuf::from(run.worktree_path.unwrap()), run.branch.unwrap());
    std::fs::write(wt.join("invoices.csv"), "invoices").unwrap();
    git(&wt, &["add", "invoices.csv"]);
    git(&wt, &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "-m", "invoices"]);
    git(&local, &["push", "-q", "origin", &branch]);
    let head = git(&wt, &["rev-parse", "HEAD"]);
    settings::set(&st.db, "agents_paused", &true).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let lead = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Team Lead".into(), role_key: "lead".into(),
        chat_enabled: Some(true), ..Default::default() }).unwrap();
    let qa = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "QA Agent".into(), role_key: "qa".into(), ..Default::default() }).unwrap();
    let t = T { st, task, lead, qa, project: project.id, wt, branch, head, gh, shown, _tmp: tmp };
    t.move_to("review");
    let h = t.head.clone();
    t.qa_run("qa_pass", &h);
    std::fs::write(t.gh.join("list.json"), list_json("OPEN", &t.head, &t.branch)).unwrap();
    std::fs::write(t.gh.join("merged.json"), list_json("MERGED", &t.head, &t.branch)).unwrap();
    t.view(|_| {});
    t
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
    fn qa_run(&self, outcome: &str, head: &str) -> String {
        std::thread::sleep(std::time::Duration::from_millis(5));
        let wt = self.wt.display().to_string();
        let run = core_runs::create(&self.st.db, &self.qa, &self.task, "qa", "S-qa", &wt, &wt, &self.branch, "/tmp/qa.jsonl").unwrap();
        core_runs::set_head_sha(&self.st.db, &run, head).unwrap();
        core_runs::finish(&self.st.db, &run, "succeeded", Some(&Outcome { outcome: outcome.into(), summary: "Checked".into(), issues: vec![] }),
                          120_000, 0, 0, None).unwrap();
        run
    }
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
    /// Merge in the Card tab: the window calls merge_card with the card's id (ChatCard.tsx: mergeCard(task.id)).
    async fn merge(&self) -> Result<Value, String> {
        merge_card(&self.st, &self.task).await
    }
    fn gh_calls(&self) -> Vec<String> {
        std::fs::read_to_string(self.gh.join("gh-args")).unwrap_or_default().lines().map(String::from).collect()
    }
    fn merges(&self) -> usize {
        self.gh_calls().iter().filter(|c| c.starts_with("pr merge")).count()
    }
    /// Your comments on the card (the fake agent's run left one of its own).
    fn comments(&self) -> Vec<Comment> {
        comments::list(&self.st.db, &self.task).unwrap().into_iter().filter(|c| c.author_id == self.st.you_id).collect()
    }
    fn set_link(&self, url: &str) {
        let p = projects::get(&self.st.db, &self.project).unwrap();
        projects::update(&self.st.db, &self.st.you_id, &p.id, ProjectInput { name: p.name.clone(), key: p.key.clone(), repo_path: p.repo_path.clone(),
            repo_url: Some(url.into()), default_branch: Some("main".into()), ..Default::default() }).unwrap();
    }
    /// A refusal: `why` in the words, said to you (no words for the Chief), gh merged nothing, and the card is where it
    /// was, with no comment, no merge in its activity, its worktree and no notification.
    fn refused(&self, e: &str, why: &str, column: &str) {
        assert!(e.contains(why), "expected {why:?} in: {e}");
        assert!(e.ends_with("Nothing changed.") || e.ends_with("Nothing changed in Hersir."), "{e}");
        assert!(!e.contains("don't work around this") && !e.contains("board check"), "the Chief's words aren't yours: {e}");
        assert_eq!(self.merges(), 0, "gh merged nothing: {:?}", self.gh_calls());
        let t = self.task();
        assert_eq!((t.state_name.as_str(), t.pr_state.as_deref()), (column, None), "the card stays");
        assert!(self.comments().is_empty(), "no comment: {:?}", self.comments().iter().map(|c| &c.body_md).collect::<Vec<_>>());
        assert!(!tasks::activity(&self.st.db, &self.task).unwrap().iter().any(|e| e.diff.get("merged").is_some()), "no merge in the activity");
        assert!(self.wt.exists(), "its worktree stays");
        assert!(self.shown.lock().unwrap().is_empty(), "no notification");
    }
    /// HT-64: GitHub refused the merge: `words` and the hold in the words said to you, and the card in Review on hold `hold`
    /// (of the kind merge_refused) with GitHub's words; nothing merged, no comment, no notification.
    fn held(&self, e: &str, hold: &str, words: &str) {
        assert!(e.starts_with(&format!("KADE-1 isn't merged: {words}")), "expected {words:?} in: {e}");
        assert!(e.ends_with(&format!("Hersir put it on hold ({hold}) with GitHub's words.")), "{e}");
        assert!(!e.contains("don't work around this"), "the Chief's words aren't yours: {e}");
        let t = self.task();
        assert_eq!((t.state_name.as_str(), t.pr_state.as_deref(), t.hold.as_deref(), t.hold_kind.as_deref()),
                   ("Review", None, Some(hold), Some(HOLD_MERGE_REFUSED)));
        let reason = t.hold_reason.unwrap_or_default();
        assert!(reason.starts_with("GitHub") && reason.contains(words), "{reason}");
        assert!(self.comments().is_empty());
        assert!(self.shown.lock().unwrap().is_empty());
        assert!(self.wt.exists());
    }
}

// ---- a merge ----

#[tokio::test]
async fn merge_on_a_review_card_merges_its_pull_request_and_moves_the_card_on_as_the_chiefs_merge_does() {
    let t = setup(true).await;
    let qa_run = core_runs::list_for_task(&t.st.db, &t.task).unwrap().remove(0);
    let r = t.merge().await.unwrap();
    assert_eq!((r["ok"].as_bool(), r["done"].as_str()), (Some(true), Some("merged")), "{r}");
    assert_eq!(r["pull_request"], json!({"number": 7, "url": format!("{LINK}/pull/7"), "into": "main", "head": t.head}));
    assert_eq!(r["card"], "moved to Deploy", "{r}");
    assert_eq!(r["qa_run"]["id"], qa_run.id.as_str());
    assert_eq!(r["checks_passed"], json!(["CI / ubuntu-24.04", "CI / macos-14", "CI / windows-latest", "ci/legacy"]));
    // gh: the card's pull request read, then merged once with a merge commit at the commit QA passed
    let calls = t.gh_calls();
    assert_eq!(calls[..3], [
        format!("pr list --repo acme/shop --head {} --state all --limit 20 --json number,url,state,isDraft,headRefName,headRefOid,mergeCommit,mergeable,mergeStateStatus", t.branch),
        format!("pr view 7 --repo acme/shop --json {}", gizai_agents::github::DETAIL_FIELDS),
        format!("pr merge 7 --repo acme/shop --merge --match-head-commit {}", t.head),
    ], "{calls:?}");
    assert_eq!(t.merges(), 1, "{calls:?}");
    for never in ["--squash", "--rebase", "--admin", "--auto", "--delete-branch"] {
        assert!(!calls.iter().any(|c| c.contains(never)), "{never}: {calls:?}");
    }
    // the card moved on as when the Chief merges: Deploy, its pull request merged, its worktree and local branch gone
    let card = t.task();
    assert_eq!((card.state_name.as_str(), card.state_category.as_str(), card.pr_state.as_deref(), card.pr_url.as_deref()),
               ("Deploy", "deploy", Some("merged"), Some(format!("{LINK}/pull/7").as_str())));
    assert!(!t.wt.exists(), "its worktree is removed");
    // the comment is yours, not the Chief's: the pull request, its head commit, the QA run and the checks that passed
    let said = t.comments();
    assert_eq!(said.len(), 1, "{:?}", said.iter().map(|c| &c.body_md).collect::<Vec<_>>());
    assert_eq!(said[0].author_id, t.st.you_id, "your comment");
    assert!(!comments::list(&t.st.db, &t.task).unwrap().iter().any(|c| c.author_id == t.lead), "none by the Chief");
    for part in [format!("[#7]({LINK}/pull/7)"), "into main with a merge commit".into(), format!("`{}`", t.head), qa_run.id.clone(),
                 "4 checks passed: CI / ubuntu-24.04, CI / macos-14, CI / windows-latest, ci/legacy".into()] {
        assert!(said[0].body_md.contains(&part), "{part:?} in: {}", said[0].body_md);
    }
    // the activity says you merged it, and the card went from Review to Deploy
    let a = tasks::activity(&t.st.db, &t.task).unwrap();
    let merged = a.iter().find(|e| e.diff.get("merged").is_some()).expect("a merge in the activity");
    let you = gizai_core::users::list(&t.st.db).unwrap().into_iter().find(|p| p.id == t.st.you_id).map(|p| p.name);
    assert!(you.is_some());
    assert_eq!(merged.actor_name, you, "{merged:?}");
    assert_ne!(merged.actor_name.as_deref(), Some("Team Lead"));
    assert_eq!(merged.diff, json!({"pullRequest": format!("{LINK}/pull/7"), "merged": true, "head": t.head}));
    assert!(a.iter().any(|e| e.diff == json!({"column": ["Review", "Deploy"]})), "{a:?}");
    // no "The Chief merged …" notification: you pressed Merge
    assert!(t.shown.lock().unwrap().is_empty(), "{:?}", t.shown.lock().unwrap().iter().map(|n| &n.title).collect::<Vec<_>>());
    // merged: a second press is refused (not in Review) and merges nothing more
    let e = t.merge().await.unwrap_err();
    assert_eq!(e, "KADE-1 is in Deploy, not Review: only a card in Review that QA passed can be merged. Nothing changed.");
    assert_eq!(t.merges(), 1);
}

#[tokio::test]
async fn merge_counts_without_the_chief_may_merge_switch_because_you_press_it() {
    let t = setup(false).await;
    assert!(!projects::get(&t.st.db, &t.project).unwrap().lead_may_merge);
    // the Chief's own merge is refused by the switch ...
    let e = crate::tools::call(&t.st, &t.lead, "merge_pull_request", json!({"task": "KADE-1"})).await.unwrap_err();
    assert!(e.contains("its Chief may merge switch is off"), "{e}");
    assert_eq!(t.merges(), 0);
    // ... yours isn't
    let r = t.merge().await.unwrap();
    assert_eq!(r["card"], "moved to Deploy", "{r}");
    assert_eq!(t.task().state_name, "Deploy");
    assert_eq!(t.merges(), 1);
}

#[tokio::test]
async fn merge_finds_the_card_by_its_identifier_too() {
    let t = setup(true).await;
    let r = merge_card(&t.st, "KADE-1").await.unwrap();
    assert_eq!(r["done"], "merged", "{r}");
    assert_eq!(t.task().state_name, "Deploy");
}

// ---- refused with the reason, nothing changes ----

#[tokio::test]
async fn merge_on_a_pull_request_with_a_failed_check_is_refused_with_the_reason() {
    let t = setup(true).await;
    t.view(|v| v["statusCheckRollup"][2] = job("windows-latest", "COMPLETED", json!("FAILURE")));
    let e = t.merge().await.unwrap_err();
    t.refused(&e, "KADE-1 isn't merged: 1 check on pull request #7 failed: CI / windows-latest.", "Review");
    // more than one, a cancelled job and a failed commit status among them
    t.view(|v| {
        v["statusCheckRollup"][1] = job("macos-14", "COMPLETED", json!("CANCELLED"));
        v["statusCheckRollup"][2] = job("windows-latest", "COMPLETED", json!("TIMED_OUT"));
        v["statusCheckRollup"][3]["state"] = json!("ERROR");
    });
    let e = t.merge().await.unwrap_err();
    t.refused(&e, "3 checks on pull request #7 failed: CI / macos-14, CI / windows-latest, ci/legacy", "Review");
    // the checks pass again: it merges
    t.view(|_| {});
    t.merge().await.unwrap();
    assert_eq!(t.task().state_name, "Deploy");
}

#[tokio::test]
async fn merge_is_refused_with_the_reason_while_a_check_runs_on_conflicts_and_without_checks() {
    let t = setup(true).await;
    t.view(|v| { v["statusCheckRollup"][1] = job("macos-14", "IN_PROGRESS", Value::Null); v["mergeStateStatus"] = json!("UNSTABLE"); });
    let e = t.merge().await.unwrap_err();
    t.refused(&e, "1 of 4 checks on pull request #7 is still running (CI / macos-14): wait until it has finished", "Review");
    // HT-64: a conflict puts the card on hold merge_conflict with GitHub's words
    t.view(|v| { v["mergeable"] = json!("CONFLICTING"); v["mergeStateStatus"] = json!("DIRTY"); });
    let e = t.merge().await.unwrap_err();
    t.held(&e, "merge_conflict", "pull request #7 has merge conflicts with main (GitHub: mergeable CONFLICTING, merge state DIRTY)");
    assert_eq!(t.merges(), 0);
    tasks::update(&t.st.db, &t.st.you_id, &t.task, TaskPatch { hold: Some(String::new()), ..Default::default() }).unwrap();
    t.view(|v| v["statusCheckRollup"] = json!([]));
    let e = t.merge().await.unwrap_err();
    t.refused(&e, "no checks have run on pull request #7 yet", "Review");
    // something pushed after QA
    t.view(|v| v["headRefOid"] = json!("0123456789abcdef0123456789abcdef01234567"));
    let e = t.merge().await.unwrap_err();
    t.refused(&e, "something was pushed after QA", "Review");
}

#[tokio::test]
async fn merge_is_refused_with_the_reason_when_the_card_isnt_ready() {
    let t = setup(true).await;
    t.move_to("testing");
    let e = t.merge().await.unwrap_err();
    t.refused(&e, "KADE-1 is in Testing, not Review", "Testing");
    t.move_to("review");
    let h = t.head.clone();
    t.qa_run("qa_fail", &h);
    let e = t.merge().await.unwrap_err();
    t.refused(&e, "KADE-1's latest QA verdict is qa_fail", "Review");
    t.qa_run("qa_pass", &h);
    tasks::update(&t.st.db, &t.st.you_id, &t.task, TaskPatch { hold: Some("needs_decision".into()), hold_reason: Some("Which date format?".into()),
        ..Default::default() }).unwrap();
    let e = t.merge().await.unwrap_err();
    t.refused(&e, "KADE-1 is on hold (needs_decision: Which date format?)", "Review");
    assert!(!t.gh_calls().iter().any(|c| c.starts_with("pr ")), "gh never asked: {:?}", t.gh_calls());
}

#[tokio::test]
async fn merge_puts_the_card_on_hold_with_githubs_words_when_github_refuses_and_changes_nothing_without_an_answer() {
    let t = setup(true).await;
    // no answer from GitHub (gh times out): nothing changes
    std::fs::write(t.gh.join("merge.err"), "Post \"https://api.github.com/graphql\": dial tcp: i/o timeout\n").unwrap();
    let e = t.merge().await.unwrap_err();
    assert!(e.starts_with("GitHub didn't merge pull request #7 of KADE-1: ") && e.contains("i/o timeout"), "{e}");
    assert!(e.ends_with("Nothing changed in Hersir."), "no 'tell the user' for you: {e}");
    let card = t.task();
    assert_eq!((card.state_name.as_str(), card.pr_state.as_deref(), card.hold.as_deref()), ("Review", None, None));
    // HT-64: GitHub refuses it: on hold blocked, with GitHub's words
    std::fs::write(t.gh.join("merge.err"), "GraphQL: Head branch was modified. Review and try the merge again. (mergePullRequest)\n").unwrap();
    let e = t.merge().await.unwrap_err();
    t.held(&e, "blocked", "GitHub didn't merge pull request #7: GraphQL: Head branch was modified.");
}

#[tokio::test]
async fn merge_changes_nothing_when_github_hit_its_rate_limit_or_gh_said_nothing() {
    // HT-64 QA: GitHub didn't look at the merge (the shared account's rate limit, or gh failed without words): no hold
    let t = setup(true).await;
    for err in ["GraphQL: API rate limit already exceeded for user ID 1234567. (mergePullRequest)\n",
                "HTTP 403: API rate limit exceeded for user ID 1234567. (https://api.github.com/graphql)\n", ""] {
        std::fs::write(t.gh.join("merge.err"), err).unwrap();
        let e = t.merge().await.unwrap_err();
        let said = if err.is_empty() { "gh failed" } else { err.trim() };
        assert!(e.starts_with("GitHub didn't merge pull request #7 of KADE-1: ") && e.contains(said), "{err:?}: {e}");
        assert!(e.ends_with("Nothing changed in Hersir."), "{err:?}: {e}");
        let card = t.task();
        assert_eq!((card.state_name.as_str(), card.pr_state.as_deref(), card.hold.as_deref(), card.hold_kind.as_deref()),
                   ("Review", None, None, None), "{err:?}");
        assert!(t.comments().is_empty(), "{err:?}");
        assert!(t.shown.lock().unwrap().is_empty(), "{err:?}");
    }
}

#[tokio::test]
async fn merge_on_a_bitbucket_project_or_one_without_a_link_is_refused_with_the_reason() {
    let t = setup(true).await;
    t.set_link("https://bitbucket.org/acme/shop");
    let e = t.merge().await.unwrap_err();
    assert_eq!(e, "KADE is on Bitbucket: Hersir merges pull requests on GitHub only, for now. Merge KADE-1 on Bitbucket. Nothing changed.");
    t.refused(&e, "Merge KADE-1 on Bitbucket", "Review");
    t.set_link("https://gitlab.com/acme/shop");
    let e = t.merge().await.unwrap_err();
    t.refused(&e, "KADE isn't linked to a GitHub repository", "Review");
    assert!(t.gh_calls().is_empty());
}

#[tokio::test]
async fn merge_of_a_card_that_isnt_there_says_so() {
    let t = setup(true).await;
    let e = merge_card(&t.st, "KADE-99").await.unwrap_err();
    assert!(e.contains("No task KADE-99"), "{e}");
    assert!(t.gh_calls().is_empty());
}

// This whole file is test code, but it is a file of its own under src: scripts/hersir-name.test.mjs (GA-434) reads every
// Rust file there and skips a file's tests only from `#[cfg(test)] mod` to its end. So the path that names the agents'
// crate (its fake Claude Code, as tests/it uses it) sits in such a module, last.
#[cfg(test)]
mod fake {
    pub const CLAUDE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude.sh");
}
