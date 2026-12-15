//! HT-93 QA: cards in Deploy, and cards whose pull request is merged or closed, no longer wait for you, everywhere that
//! follows `tasks::needs_you`:
//! - `waiting()` (the blocks under Waiting for you) has no deploy entry and no "is ready to deploy"; the pill's count
//!   (`waiting::count`), the status bar's review count (`per_project`, `status_bar`), the desktop notifications (`inbox`),
//!   `read_waiting` and `show_progress`'s waiting count leave them out too. A card in Review with an open or draft pull
//!   request, or none, still waits.
//! - End to end with a fake gh: a card in Review whose pull request GitHub says is merged moves to Deploy at the PR check
//!   and leaves every one of them at the next read, with no "is merged and waits for deploy" notification; one closed
//!   without a merge stays in Review and leaves them all the same.
//! "GitHub" is a local repository and gh a fake that answers `pr list --head <branch>` from a file, so nothing here
//! reaches GitHub.
use std::path::Path;
#[cfg(unix)]
use std::path::PathBuf;
#[cfg(unix)]
use std::process::Command;

use gizai_core::model::*;
use gizai_core::{projects, pulls, settings, tasks, team};
use gizai_lib::status_bar::status_bar;
use gizai_lib::{AppState, notifications, tools, waiting};
use serde_json::json;
#[cfg(unix)]
use serde_json::Value;

/// Hersir with the Chief; nothing starts on a card that moves.
fn hersir(dir: &Path) -> (AppState, String) {
    let st = gizai_lib::test_state(dir);
    settings::set(&st.db, "agents_paused", &true).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let lead = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    (st, lead)
}

fn column(st: &AppState, category: &str) -> String {
    team::get(&st.db, &team::list(&st.db).unwrap()[0].id).unwrap().states.into_iter().find(|s| s.category == category).unwrap().id
}

fn card(st: &AppState, project: &str, title: &str, category: &str, to: Option<&str>) -> String {
    tasks::create(&st.db, &st.you_id, TaskInput { project_id: project.into(), title: title.into(), state_id: Some(column(st, category)),
        assignee_id: to.map(String::from), ..Default::default() }).unwrap()
}

/// Everything that counts what waits for you, for `project`: the blocks' titles (sorted), the pill's count, the status bar's
/// review count and chip, the notifications' titles (sorted), read_waiting's cards and show_progress's waiting.
#[derive(Debug, PartialEq)]
struct Counts { blocks: Vec<String>, pill: usize, review: i64, chip: (String, i64), notices: Vec<String>, read: Vec<String>, progress: i64 }

async fn counts(st: &AppState, lead: &str, project: &str, key: &str) -> Counts {
    let s = st.clone();
    let entries = tokio::task::spawn_blocking(move || waiting::entries(&s, true).unwrap()).await.unwrap();
    for w in &entries {
        assert!(w.kind != "deploy" && !w.title.contains("ready to deploy"), "HT-93: no Deploy block: {w:?}");
    }
    let mut blocks: Vec<String> = entries.iter().map(|w| format!("{} {}", w.kind, w.card.as_ref().map(|c| c.title.as_str()).unwrap_or(""))).collect();
    blocks.sort();
    let review = waiting::per_project(&entries).get(project).map(|w| w.review).unwrap_or(0);
    let bar = status_bar(st).unwrap();
    let chip = bar.iter().find(|s| s.project.id == project).map(|s| (s.state.clone(), s.waiting)).unwrap_or(("idle".into(), 0));
    let mut notices: Vec<String> = notifications::inbox(&st.db, &st.you_id).unwrap().into_iter().map(|i| i.notice.title).collect();
    notices.sort();
    let v = tools::call(st, lead, "read_waiting", json!({})).await.unwrap();
    let mut read: Vec<String> = v["items"].as_array().unwrap().iter().map(|i| format!("{} {}", i["column"].as_str().unwrap(), i["title"].as_str().unwrap()))
        .collect();
    read.sort();
    assert_eq!(v["count"].as_u64(), Some(read.len() as u64), "{v}");
    let p = tools::call(st, lead, "show_progress", json!({"project": key})).await.unwrap();
    Counts { blocks, pill: waiting::count(st).unwrap(), review, chip, notices, read, progress: p["waiting"].as_i64().unwrap() }
}

#[tokio::test(flavor = "multi_thread")]
async fn cards_in_deploy_and_cards_whose_pull_request_is_merged_or_closed_wait_nowhere_and_the_others_in_review_still_do() {
    let tmp = tempfile::tempdir().unwrap();
    let (st, lead) = hersir(tmp.path());
    let p = projects::create(&st.db, &st.you_id, ProjectInput { name: "Beyonder".into(), key: "BEYO".into(), ..Default::default() }).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let be = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Backend Agent".into(), role_key: "backend".into(), ..Default::default() }).unwrap();
    let pr = |c: &str, state: &str| pulls::record(&st.db, None, c, "https://github.com/acme/beyonder/pull/77", state, false).unwrap();
    let you = st.you_id.clone();

    // in Deploy, whoever has it; BEYO-31 merged on GitHub
    let beyo31 = card(&st, &p, "Floating contact button", "deploy", Some(you.as_str()));
    pr(&beyo31, "merged");
    card(&st, &p, "Deploy: no one", "deploy", None);
    card(&st, &p, "Deploy: an agent's", "deploy", Some(be.as_str()));
    // in Review: merged or closed, also while the card is still there
    let merged = card(&st, &p, "Review: merged", "review", Some(you.as_str()));
    pr(&merged, "merged");
    let closed = card(&st, &p, "Review: closed", "review", None);
    pr(&closed, "closed");
    // in Review and still to review: open, draft, none
    let open = card(&st, &p, "Review: open", "review", Some(you.as_str()));
    pr(&open, "open");
    let draft = card(&st, &p, "Review: draft", "review", Some(be.as_str()));
    pr(&draft, "draft");
    card(&st, &p, "Review: no pull request", "review", None);

    let got = counts(&st, &lead, &p, "BEYO").await;
    assert_eq!(got, Counts {
        blocks: vec!["review Review: draft".into(), "review Review: no pull request".into(), "review Review: open".into()],
        pill: 3, review: 3, chip: ("review".into(), 3),
        notices: ["BEYO-6", "BEYO-7", "BEYO-8"].iter().map(|i| format!("{i} waits for your review")).collect(),
        read: vec!["Review Review: draft".into(), "Review Review: no pull request".into(), "Review Review: open".into()],
        progress: 3,
    });
    assert!(!got.notices.iter().any(|n| n.contains("waits for deploy")));

    // a card on hold in Deploy still waits, as a hold
    tasks::update(&st.db, &you, &beyo31, TaskPatch { hold: Some("blocked".into()), hold_reason: Some("Which host?".into()), ..Default::default() }).unwrap();
    let got = counts(&st, &lead, &p, "BEYO").await;
    assert!(got.blocks.contains(&"hold Floating contact button".to_string()), "{got:?}");
    assert_eq!((got.pill, got.review, got.progress), (4, 3, 4), "{got:?}");
    assert!(got.notices.contains(&"BEYO-1 is on hold: Which host?".to_string()), "{got:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_card_moved_from_review_to_deploy_leaves_at_the_next_read() {
    let tmp = tempfile::tempdir().unwrap();
    let (st, lead) = hersir(tmp.path());
    let p = projects::create(&st.db, &st.you_id, ProjectInput { name: "Beyonder".into(), key: "BEYO".into(), ..Default::default() }).unwrap();
    let you = st.you_id.clone();
    let c = card(&st, &p, "Floating contact button", "review", Some(you.as_str()));
    notifications::look(&st);
    let before = counts(&st, &lead, &p, "BEYO").await;
    assert_eq!((before.pill, before.review, before.chip.clone(), before.progress), (1, 1, ("review".into(), 1), 1), "{before:?}");

    tasks::move_to(&st.db, &st.you_id, &c, &column(&st, "deploy"), "z9").unwrap();
    let after = counts(&st, &lead, &p, "BEYO").await;
    assert_eq!(after, Counts { blocks: vec![], pill: 0, review: 0, chip: ("idle".into(), 0), notices: vec![], read: vec![], progress: 0 });
    assert!(notifications::look(&st).is_empty(), "no \"is merged and waits for deploy\"");
}

// ---- end to end: the PR check sees the merge or the close on "GitHub" ----

#[cfg(unix)]
const ID: &[&str] = &["-c", "user.email=t@t", "-c", "user.name=t", "-c", "commit.gpgsign=false"];

#[cfg(unix)]
fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git").args(ID).args(args).current_dir(dir).output().unwrap();
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8(o.stdout).unwrap().trim().to_string()
}

/// Writes an executable script through a child `sh`, so this process never holds it open for writing (ETXTBSY).
#[cfg(unix)]
fn write_script(path: &Path, script: &str) {
    use std::io::Write;
    let mut sh = Command::new("sh").args(["-c", r#"cat > "$1" && chmod 755 "$1""#, "sh"]).arg(path)
        .stdin(std::process::Stdio::piped()).spawn().unwrap();
    sh.stdin.take().unwrap().write_all(script.as_bytes()).unwrap();
    assert!(sh.wait().unwrap().success(), "can't write {}", path.display());
}

/// A fake gh: `pr list ... --head <branch>` answers with dir/head.json; anything else fails.
#[cfg(unix)]
fn fake_gh(dir: &Path) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let gh = dir.join("gh");
    write_script(&gh, &format!(r#"#!/bin/sh
d='{d}'
echo "$*" >> "$d/gh-args"
case "$1 $2" in
  "pr list") if [ -f "$d/head.json" ]; then cat "$d/head.json"; else echo '[]'; fi; exit 0 ;;
esac
echo "unknown command: $*" >&2; exit 1
"#, d = dir.display()));
    gh
}

/// Project BEYO at https://github.com/acme/beyonder (its local clone, with main) and card BEYO-1 in Review, assigned to
/// you, on a branch with a commit of its own, following pull request #77 as open.
#[cfg(unix)]
struct Gh { st: AppState, lead: String, project: String, card: String, gh: PathBuf, branch: String, tip: String, url: String }

#[cfg(unix)]
fn on_github(dir: &Path) -> Gh {
    let (st, lead) = hersir(dir);
    let gh = dir.join("gh");
    settings::set(&st.db, "gh_bin", &fake_gh(&gh).to_string_lossy().to_string()).unwrap();
    let local = dir.join("local");
    std::fs::create_dir(&local).unwrap();
    git(&local, &["init", "-q", "-b", "main"]);
    git(&local, &["commit", "-q", "--allow-empty", "-m", "init"]);
    let branch = "hersir/beyo-1-floating-contact-button".to_string();
    let tree = git(&local, &["rev-parse", "main^{tree}"]);
    let tip = git(&local, &["commit-tree", &tree, "-p", "main", "-m", "the card's work"]);
    git(&local, &["update-ref", &format!("refs/heads/{branch}"), &tip]);
    let project = projects::create(&st.db, &st.you_id, ProjectInput { name: "Beyonder".into(), key: "BEYO".into(),
        repo_path: Some(local.to_string_lossy().into()), repo_url: Some("https://github.com/acme/beyonder".into()), default_branch: Some("main".into()),
        ..Default::default() }).unwrap();
    let you = st.you_id.clone();
    let card = card(&st, &project, "Floating contact button", "review", Some(you.as_str()));
    st.db.write(None, |w| { w.conn().execute("UPDATE tasks SET branch=?2 WHERE id=?1", [card.as_str(), branch.as_str()])?; Ok(()) }).unwrap();
    let url = "https://github.com/acme/beyonder/pull/77".to_string();
    pulls::record(&st.db, None, &card, &url, "open", false).unwrap();
    Gh { st, lead, project, card, gh, branch, tip, url }
}

#[cfg(unix)]
impl Gh {
    /// GitHub lists the card's pull request as `state` (OPEN, MERGED or CLOSED).
    fn says(&self, state: &str) {
        std::fs::write(self.gh.join("head.json"), json!([{"number": 77, "url": self.url, "state": state, "isDraft": false,
            "headRefName": self.branch, "headRefOid": self.tip, "mergeCommit": null}]).to_string()).unwrap();
    }
    /// Hersir's PR check on the card (`check_blocking`), as after a merge or when you open it.
    async fn check(&self) {
        gizai_lib::pulls::check(&self.st, &self.card).await.unwrap();
    }
    fn task(&self) -> Task { tasks::get(&self.st.db, &self.card).unwrap() }
    async fn counts(&self) -> Counts { counts(&self.st, &self.lead, &self.project, "BEYO").await }
}

#[cfg(unix)]
fn waits(n: usize, title: &str) -> Counts {
    let one = |s: String| if n == 1 { vec![s] } else { vec![] };
    Counts { blocks: one(format!("review {title}")), pill: n, review: n as i64, chip: if n == 1 { ("review".into(), 1) } else { ("idle".into(), 0) },
             notices: one("BEYO-1 waits for your review".into()), read: one(format!("Review {title}")), progress: n as i64 }
}

// Linux and macOS only: the fake gh is a shell script, which Windows can't start.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn merged_by_hand_on_github_the_pr_check_moves_it_to_deploy_and_it_leaves_waiting_for_you_without_a_deploy_notification() {
    let tmp = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let g = on_github(tmp.path());
    g.says("OPEN");
    g.check().await;
    assert_eq!((g.task().state_name.as_str(), g.task().pr_state.as_deref()), ("Review", Some("open")));
    assert_eq!(g.counts().await, waits(1, "Floating contact button"), "open: it waits for your review");
    notifications::look(&g.st);

    // Jefsev merges #77 on GitHub; the next PR check sees it
    g.says("MERGED");
    g.check().await;
    let t = g.task();
    assert_eq!((t.state_name.as_str(), t.pr_state.as_deref()), ("Deploy", Some("merged")), "the PR check moved it on");
    assert_eq!(g.counts().await, waits(0, ""), "the next read: it waits nowhere");
    assert!(notifications::look(&g.st).is_empty(), "no \"is merged and waits for deploy\"");
    let s = g.st.clone();
    let shown: Vec<Value> = waiting::waiting(&s).await.unwrap().iter().map(|w| serde_json::to_value(w).unwrap()).collect();
    assert_eq!(shown, Vec::<Value>::new(), "no Deploy block");
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn closed_without_a_merge_it_stays_in_review_and_leaves_waiting_for_you_once_the_pr_check_saw_it() {
    let tmp = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let g = on_github(tmp.path());
    assert_eq!(g.counts().await, waits(1, "Floating contact button"));
    g.says("CLOSED");
    g.check().await;
    let t = g.task();
    assert_eq!((t.state_name.as_str(), t.pr_state.as_deref()), ("Review", Some("closed")), "it stays in Review, on the board");
    assert_eq!(g.counts().await, waits(0, ""), "but no longer waits for you");
}
