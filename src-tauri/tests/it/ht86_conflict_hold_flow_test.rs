//! HT-86 QA: Hersir flags a pull request that conflicts with main, end to end with a fake gh (never the real one).
//! - A card in Review whose open pull request GitHub lists as CONFLICTING or DIRTY goes on hold `merge_conflict` within one
//!   round of the PR check, in the list call it makes anyway, with "Pull request #463 conflicts with main: its Coordinator
//!   sends it back to QA." Once per pull request and latest commit: taken off while still in Review (the Coordinator's
//!   clear_hold just before its move_task), it doesn't come back for the same commit.
//! - MERGEABLE takes that hold off; UNKNOWN changes nothing; every other hold stays.
//! - A card already on hold keeps its hold; a card in Testing or To do gets none.
//! - For you the card stays a review entry under Waiting for you (and in the status bar and read_waiting), and its hold sends
//!   no "on hold" notification.
//! "GitHub" is a local bare repository the project's clone reaches only through a file URL (no other transport allowed),
//! and gh a fake that answers `pr list` from a file, so nothing here reaches GitHub.
// Linux and macOS only: the fake gh is a shell script, which Windows can't start.
#![cfg(unix)]
use std::path::{Path, PathBuf};
use std::process::Command;

use gizai_core::model::*;
use gizai_core::{chat, coordinator, projects, settings, tasks, team};
use gizai_lib::AppState;
use gizai_lib::status_bar::status_bar;
use gizai_lib::waiting;
use serde_json::{Value, json};

const LINK: &str = "https://github.com/acme/hersir";
const FIELDS: &str = "number,url,state,isDraft,headRefName,headRefOid,mergeCommit,mergeable,mergeStateStatus";
const REASON: &str = "Pull request #463 conflicts with main: its Coordinator sends it back to QA.";
const BRANCH: &str = "hersir/ht-1-x";

const ID: &[&str] = &["-c", "user.email=t@t", "-c", "user.name=t", "-c", "commit.gpgsign=false"];

fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git").args(ID).args(args).current_dir(dir).output().unwrap();
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8(o.stdout).unwrap().trim().to_string()
}

/// Writes an executable script through a child `sh`, so this process never holds it open for writing (ETXTBSY).
fn write_script(path: &Path, script: &str) {
    use std::io::Write;
    let mut sh = Command::new("sh").args(["-c", r#"cat > "$1" && chmod 755 "$1""#, "sh"]).arg(path)
        .stdin(std::process::Stdio::piped()).spawn().unwrap();
    sh.stdin.take().unwrap().write_all(script.as_bytes()).unwrap();
    assert!(sh.wait().unwrap().success(), "can't write {}", path.display());
}

/// A fake gh: each call's arguments go to dir/gh-args; `pr list` answers with dir/list.json; anything else fails.
fn fake_gh(dir: &Path) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let gh = dir.join("gh");
    write_script(&gh, &format!(r#"#!/bin/sh
d='{d}'
echo "$*" >> "$d/gh-args"
case "$1 $2" in
  "pr list") if [ -f "$d/list.json" ]; then cat "$d/list.json"; else echo '[]'; fi; exit 0 ;;
esac
echo "unknown command: $*" >&2; exit 1
"#, d = dir.display()));
    gh
}

/// A temp folder by its real path, the way git and Hersir report it (on macOS /var/folders is /private/var/folders).
fn real_tempdir() -> tempfile::TempDir {
    tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap()
}

/// Hersir with the Chief and its main chat; project HT at https://github.com/acme/hersir with main as its main branch
/// (a local clone of a bare "GitHub"), and card HT-1 its Coordinator made, in Review on branch hersir/ht-1-x with a commit
/// of its own, following pull request #463. Nothing starts on a card that moves.
struct F { st: AppState, chief: String, card: String, coordinator: String, url: String, tip: String, gh: PathBuf, _tmp: tempfile::TempDir }

fn setup() -> F {
    let tmp = real_tempdir();
    let dir = tmp.path();
    let st = gizai_lib::test_state(dir);
    settings::set(&st.db, "agents_paused", &true).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let chief = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    chat::main_thread(&st.db, &st.you_id, &chief).unwrap();
    let gh = dir.join("gh");
    settings::set(&st.db, "gh_bin", &fake_gh(&gh).to_string_lossy().to_string()).unwrap();

    // "GitHub": a bare repository; the clone reaches https://github.com/acme/ only there, and over no transport but files
    let src = dir.join("src");
    std::fs::create_dir(&src).unwrap();
    git(&src, &["init", "-q", "-b", "main"]);
    git(&src, &["commit", "-q", "--allow-empty", "-m", "init"]);
    let bare = dir.join("github/acme/hersir");
    git(dir, &["clone", "-q", "--bare", src.to_str().unwrap(), bare.to_str().unwrap()]);
    let local = dir.join("local");
    let rewrite = format!("url.{}/.insteadOf=https://github.com/acme/", dir.join("github/acme").display());
    git(dir, &["clone", "-q", "-c", &rewrite, "-c", "protocol.allow=never", "-c", "protocol.file.allow=always", LINK, local.to_str().unwrap()]);
    let tree = git(&local, &["rev-parse", "main^{tree}"]);
    let tip = git(&local, &["commit-tree", &tree, "-p", "main", "-m", "the card's work"]);
    git(&local, &["update-ref", &format!("refs/heads/{BRANCH}"), &tip]);

    let ht = projects::create(&st.db, &st.you_id, ProjectInput { name: "Hersir trimmed".into(), key: "HT".into(),
        repo_path: Some(local.to_string_lossy().into()), repo_url: Some(LINK.into()), default_branch: Some("main".into()), ..Default::default() }).unwrap();
    coordinator::ensure(&st.db, &st.you_id, &ht).unwrap();
    let coordinator = coordinator::of(&st.db, &ht).unwrap().expect("HT's Coordinator").actor_id;
    let card = tasks::create(&st.db, &coordinator, TaskInput { project_id: ht, title: "Rows get conflicts".into(), state_id: Some(column(&st, "review")),
        assignee_id: Some(coordinator.clone()), ..Default::default() }).unwrap();
    st.db.write(None, |w| { w.conn().execute("UPDATE tasks SET branch=?2 WHERE id=?1", [card.as_str(), BRANCH])?; Ok(()) }).unwrap();
    let url = format!("{LINK}/pull/463");
    gizai_core::pulls::record(&st.db, None, &card, &url, "open", false).unwrap();
    assert_eq!(tasks::get(&st.db, &card).unwrap().identifier, "HT-1");
    F { st, chief, card, coordinator, url, tip, gh, _tmp: tmp }
}

fn column(st: &AppState, category: &str) -> String {
    team::get(&st.db, &team::list(&st.db).unwrap()[0].id).unwrap().states.into_iter().find(|s| s.category == category).unwrap().id
}

impl F {
    /// gh lists pull request #463 from the card's branch, open, at commit `head`, with GitHub's `mergeable` and `mergeStateStatus`.
    fn gh_says(&self, mergeable: &str, status: &str, head: &str) {
        std::fs::write(self.gh.join("list.json"), json!([{"number": 463, "url": self.url, "state": "OPEN", "isDraft": false,
            "headRefName": BRANCH, "headRefOid": head, "mergeCommit": null, "mergeable": mergeable, "mergeStateStatus": status}]).to_string()).unwrap();
    }
    fn gh_calls(&self) -> Vec<String> {
        std::fs::read_to_string(self.gh.join("gh-args")).unwrap_or_default().lines().map(String::from).collect()
    }
    /// Check now on the card: the PR check's `check_blocking`, with gh's call for its branch.
    async fn check(&self) {
        gizai_lib::pulls::check(&self.st, &self.card).await.unwrap();
    }
    fn task(&self) -> Task {
        tasks::get(&self.st.db, &self.card).unwrap()
    }
    fn hold(&self) -> (Option<String>, Option<String>, Option<String>) {
        let t = self.task();
        (t.hold, t.hold_reason, t.hold_kind)
    }
    fn conflict_hold(&self) -> (Option<String>, Option<String>, Option<String>) {
        (Some("merge_conflict".into()), Some(REASON.into()), Some(HOLD_MERGE_REFUSED.into()))
    }
    /// The card's row version: it goes up with every write.
    fn version(&self) -> i64 {
        self.st.db.read(|c| Ok(c.query_row("SELECT version FROM tasks WHERE id=?1", [self.card.as_str()], |r| r.get(0))?)).unwrap()
    }
    /// The card's latest change: (who, its diff).
    fn last_change(&self) -> (Option<String>, Value) {
        self.st.db.read(|c| Ok(c.query_row("SELECT actor_id, diff_json FROM changes WHERE table_name='tasks' AND row_id=?1 ORDER BY hlc DESC LIMIT 1",
            [self.card.as_str()], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, String>(1)?)))?))
            .map(|(a, d)| (a, serde_json::from_str(&d).unwrap())).unwrap()
    }
    /// update_task with clear_hold, as `actor`.
    fn clear_hold(&self, actor: &str) {
        tasks::update(&self.st.db, actor, &self.card, TaskPatch { hold: Some(String::new()), ..Default::default() }).unwrap();
    }
    fn hold_by_hand(&self, hold: &str, reason: &str) {
        tasks::update(&self.st.db, &self.st.you_id, &self.card, TaskPatch { hold: Some(hold.into()), hold_reason: Some(reason.into()),
            ..Default::default() }).unwrap();
    }
    /// move_task as the Coordinator: the card keeps its hold.
    fn move_task(&self, category: &str) {
        tasks::move_to_held(&self.st.db, &self.coordinator, &self.card, &column(&self.st, category), "a1", None).unwrap();
    }
}

// ---- criterion 1: within one PR check round, with the reason that names the pull request ----

#[tokio::test]
async fn a_review_card_whose_pull_request_conflicts_goes_on_hold_within_one_round_in_the_call_it_makes_anyway_and_once() {
    let f = setup();
    f.gh_says("CONFLICTING", "DIRTY", &f.tip);
    let checked = gizai_lib::pulls::check_all(&f.st).await;
    assert_eq!(checked.iter().map(|c| (c.task_id.as_str(), c.changed)).collect::<Vec<_>>(), [(f.card.as_str(), true)]);
    assert_eq!(f.hold(), f.conflict_hold(), "on hold merge_conflict, of a refused merge's kind, with the reason");
    let t = f.task();
    assert_eq!((t.state_name.as_str(), t.assignee_name.as_deref()), ("Review", Some("HT Coordinator")), "Hersir doesn't move it");
    assert!(t.held_for_conflict());
    let (actor, diff) = f.last_change();
    assert_eq!((actor, diff["hold"].as_str(), diff["holdReason"].as_str()), (None, Some("merge_conflict"), Some(REASON)), "as Hersir");
    // one light call for the repository, with mergeable and mergeStateStatus: no call of its own for the card, no pr view
    assert_eq!(f.gh_calls(), [format!("pr list --repo acme/hersir --state all --limit 100 --json {FIELDS}")]);

    // once: the next look at the same commit changes nothing
    let version = f.version();
    f.check().await;
    assert_eq!(f.gh_calls().last().unwrap(), &format!("pr list --repo acme/hersir --head {BRANCH} --state all --limit 20 --json {FIELDS}"));
    assert_eq!((f.hold(), f.version()), (f.conflict_hold(), version));

    // the Coordinator takes the hold off just before it moves the card: a look in between doesn't put it back
    f.clear_hold(&f.coordinator);
    assert_eq!(f.hold(), (None, None, None));
    f.check().await;
    assert_eq!(f.hold(), (None, None, None), "not again for the same pull request and commit");
    // a new commit that still conflicts: on hold again
    f.gh_says("CONFLICTING", "DIRTY", "0123456789abcdef0123456789abcdef01234567");
    f.check().await;
    assert_eq!(f.hold(), f.conflict_hold());
}

#[tokio::test]
async fn dirty_alone_or_conflicting_alone_is_a_conflict_too_and_the_reason_names_the_projects_main_branch() {
    for (mergeable, status) in [("UNKNOWN", "DIRTY"), ("CONFLICTING", "UNKNOWN")] {
        let f = setup();
        f.gh_says(mergeable, status, &f.tip);
        f.check().await;
        assert_eq!(f.hold(), f.conflict_hold(), "{mergeable} {status}");
    }
    // a project whose main branch is develop
    let f = setup();
    let p = projects::get(&f.st.db, f.task().project_id.as_deref().unwrap()).unwrap();
    projects::update(&f.st.db, &f.st.you_id, &p.id, ProjectInput { name: p.name.clone(), key: p.key.clone(), repo_path: p.repo_path.clone(),
        repo_url: p.repo_url.clone(), default_branch: Some("develop".into()), ..Default::default() }).unwrap();
    f.gh_says("CONFLICTING", "DIRTY", &f.tip);
    f.check().await;
    assert_eq!(f.hold().1.as_deref(), Some("Pull request #463 conflicts with develop: its Coordinator sends it back to QA."));
}

// ---- criterion 3: the hold comes off once GitHub says it can merge; UNKNOWN changes nothing ----

#[tokio::test]
async fn mergeable_takes_the_hold_off_and_unknown_changes_nothing() {
    let f = setup();
    // UNKNOWN on a free card: no hold
    f.gh_says("UNKNOWN", "UNKNOWN", &f.tip);
    f.check().await;
    assert_eq!(f.hold(), (None, None, None));
    f.gh_says("CONFLICTING", "DIRTY", &f.tip);
    f.check().await;
    assert_eq!(f.hold(), f.conflict_hold());
    // UNKNOWN while GitHub works it out again: the hold stays, nothing written
    let version = f.version();
    f.gh_says("UNKNOWN", "UNKNOWN", &f.tip);
    f.check().await;
    assert_eq!((f.hold(), f.version()), (f.conflict_hold(), version));
    // MERGEABLE: the hold comes off by itself, as Hersir
    f.gh_says("MERGEABLE", "CLEAN", &f.tip);
    f.check().await;
    assert_eq!(f.hold(), (None, None, None));
    let t = f.task();
    assert_eq!((t.state_name.as_str(), t.hold_at), ("Review", None));
    assert_eq!(f.last_change(), (None, json!({"hold": null, "released": "can merge"})));
    // still MERGEABLE (a branch rule blocks it): nothing more
    let version = f.version();
    f.gh_says("MERGEABLE", "BLOCKED", &f.tip);
    f.check().await;
    assert_eq!((f.hold(), f.version()), ((None, None, None), version));
    // conflicting again for the same commit, after it could merge: on hold again
    f.gh_says("CONFLICTING", "DIRTY", &f.tip);
    f.check().await;
    assert_eq!(f.hold(), f.conflict_hold(), "can merge forgot the commit");
}

#[tokio::test]
async fn mergeable_keeps_every_other_hold() {
    let f = setup();
    // a hold by hand, merge_conflict too
    for (hold, reason) in [("needs_decision", "Ship it?"), ("merge_conflict", "Agent: I can't rebase")] {
        f.hold_by_hand(hold, reason);
        f.gh_says("MERGEABLE", "CLEAN", &f.tip);
        f.check().await;
        assert_eq!(f.hold(), (Some(hold.into()), Some(reason.into()), None), "{hold}");
        f.clear_hold(&f.st.you_id);
    }
    // a refused merge's blocked hold
    assert!(tasks::hold_refused_merge(&f.st.db, &f.card, "blocked", "GitHub blocks merging pull request #463").unwrap());
    f.check().await;
    assert_eq!(f.hold(), (Some("blocked".into()), Some("GitHub blocks merging pull request #463".into()), Some(HOLD_MERGE_REFUSED.into())));
    // a refused merge's merge_conflict hold comes off, as the PR check's own does
    f.clear_hold(&f.st.you_id);
    assert!(tasks::hold_refused_merge(&f.st.db, &f.card, "merge_conflict", "GitHub refused the merge: conflicts").unwrap());
    f.check().await;
    assert_eq!(f.hold(), (None, None, None));
}

// ---- a card already on hold, and cards outside Review ----

#[tokio::test]
async fn a_card_already_on_hold_keeps_its_hold() {
    let f = setup();
    f.hold_by_hand("needs_decision", "Which date format?");
    f.gh_says("CONFLICTING", "DIRTY", &f.tip);
    f.check().await;
    assert_eq!(f.hold(), (Some("needs_decision".into()), Some("Which date format?".into()), None));
    // its hold answered: the next look puts the conflict's hold on
    f.clear_hold(&f.st.you_id);
    f.check().await;
    assert_eq!(f.hold(), f.conflict_hold());
}

#[tokio::test]
async fn a_card_in_testing_or_to_do_gets_no_hold_and_one_back_in_review_that_still_conflicts_does() {
    let f = setup();
    f.gh_says("CONFLICTING", "DIRTY", &f.tip);
    for category in ["testing", "ready"] {
        f.move_task(category);
        assert!(gizai_core::pulls::card(&f.st.db, &f.card).unwrap().followed(), "{category}: the PR check follows its open pull request");
        f.check().await;
        assert_eq!(f.hold(), (None, None, None), "{category}");
        gizai_lib::pulls::check_all(&f.st).await;
        assert_eq!(f.hold(), (None, None, None), "{category}, in a round");
    }

    // the Coordinator's way: held in Review, then clear_hold and move_task to Testing; QA is on it
    f.move_task("review");
    f.check().await;
    assert_eq!(f.hold(), f.conflict_hold());
    f.clear_hold(&f.coordinator);
    f.move_task("testing");
    f.check().await;
    assert_eq!((f.task().state_name.as_str(), f.hold()), ("Testing", (None, None, None)));
    // back in Review with the same commit, still conflicting: on hold again
    f.move_task("review");
    f.check().await;
    assert_eq!(f.hold(), f.conflict_hold());
}

// ---- criterion 4: for you it stays a card to review, without an "on hold" notification ----

#[tokio::test]
async fn the_card_stays_a_review_entry_under_waiting_for_you_and_its_hold_sends_no_notification() {
    let f = setup();
    let inbox = |st: &AppState| -> Vec<String> {
        gizai_lib::notifications::inbox(&st.db, &st.you_id).unwrap().into_iter().map(|i| i.notice.title).collect()
    };
    assert_eq!(inbox(&f.st), ["HT-1 waits for your review"], "before");
    f.gh_says("CONFLICTING", "DIRTY", &f.tip);
    f.check().await;
    assert_eq!(f.hold(), f.conflict_hold());

    let got = serde_json::to_value(waiting::waiting(&f.st).await.unwrap()).unwrap();
    let kinds: Vec<(&str, &str, &str)> = got.as_array().unwrap().iter()
        .map(|w| (w["id"].as_str().unwrap(), w["kind"].as_str().unwrap(), w["title"].as_str().unwrap())).collect();
    assert_eq!(kinds, [(format!("review:{}", f.card).as_str(), "review", "Hersir trimmed is ready for your review")], "{got}");
    let chip = status_bar(&f.st).unwrap().into_iter().find(|s| s.project.name == "Hersir trimmed").unwrap();
    assert_eq!((chip.state.as_str(), chip.waiting), ("review", 1), "the status bar counts it as review");
    // no "is on hold" notification; it still waits for your review, under the same key as before
    let items = gizai_lib::notifications::inbox(&f.st.db, &f.st.you_id).unwrap();
    assert_eq!(items.iter().map(|i| i.notice.title.as_str()).collect::<Vec<_>>(), ["HT-1 waits for your review"]);
    assert_eq!(items[0].key, format!("waiting:{}:review", f.card));
    // the Chief's read_waiting says it waits for your review
    let v = gizai_lib::tools::call(&f.st, &f.chief, "read_waiting", json!({})).await.unwrap();
    let item = v["items"].as_array().unwrap().iter().find(|i| i["task"] == "HT-1").expect("HT-1 listed").clone();
    assert_eq!((item["why"].as_str(), item["hold"].as_str()), (Some("waiting for your review"), Some("merge_conflict")), "{v}");

    // unlike a refused merge's blocked hold, which waits for you as a hold and notifies
    f.clear_hold(&f.st.you_id);
    assert!(tasks::hold_refused_merge(&f.st.db, &f.card, "blocked", "GitHub blocks merging pull request #463").unwrap());
    let got = serde_json::to_value(waiting::waiting(&f.st).await.unwrap()).unwrap();
    assert_eq!(got[0]["kind"], "hold", "{got}");
    assert!(inbox(&f.st).contains(&"HT-1 is on hold: GitHub blocks merging pull request #463".to_string()), "{:?}", inbox(&f.st));
}

// ---- criterion 2: the rule's steps, as the Coordinator's board check makes them ----

#[tokio::test]
async fn the_coordinators_board_check_may_send_the_card_back_to_qa_as_its_rule_says_and_the_hold_stays_off() {
    let f = setup();
    let team_id = team::list(&f.st.db).unwrap()[0].id.clone();
    let qa = team::add_agent(&f.st.db, &f.st.you_id, &team_id, AgentInput { name: "QA Agent".into(), role_key: "qa".into(), ..Default::default() }).unwrap();
    f.gh_says("CONFLICTING", "DIRTY", &f.tip);
    f.check().await;
    assert_eq!(f.hold(), f.conflict_hold());

    // its board check, which saw the finding
    let all = gizai_lib::board::findings(&f.st, gizai_core::ids::now_ms()).unwrap();
    let mine: Vec<_> = all.into_iter().filter(|x| x.task_id == f.card).collect();
    assert_eq!(mine.iter().map(|x| (x.kind.as_str(), x.code.as_str(), x.column.as_str())).collect::<Vec<_>>(), [("held", "merge_conflict", "Review")]);
    let run = gizai_core::board::create_run(&f.st.db, &f.coordinator, "S", "/tmp", "/tmp/c.jsonl", &gizai_core::board::seen_of(&mine)).unwrap();
    let call = |name: &'static str, args: Value| { let (st, who, run) = (f.st.clone(), f.coordinator.clone(), run.clone());
        async move { gizai_lib::tools::call_check(&st, &who, &run, name, args).await } };
    call("update_task", json!({"task": "HT-1", "assignee": "QA Agent"})).await.unwrap();
    call("update_task", json!({"task": "HT-1", "clear_hold": true})).await.unwrap();
    // a look of the PR check between its steps doesn't put the hold back
    f.check().await;
    assert_eq!(f.hold(), (None, None, None));
    call("move_task", json!({"task": "HT-1", "column": "Testing"})).await.unwrap();
    let words = "Sent back to QA: pull request #463 conflicts with main. QA merges the main branch in, fixes the conflicts, runs the tests of the part they touch and pushes.";
    call("comment_on_task", json!({"task": "HT-1", "body_md": words})).await.unwrap();

    let t = f.task();
    assert_eq!((t.state_name.as_str(), t.assignee_id.as_deref(), t.hold.as_deref()), ("Testing", Some(qa.as_str()), None));
    let said: Vec<String> = gizai_core::comments::list(&f.st.db, &f.card).unwrap().into_iter().map(|c| c.body_md).collect();
    assert!(said.iter().any(|b| b == words), "{said:?}");
    // in Testing the PR check puts no hold on, though it still conflicts
    f.check().await;
    assert_eq!(f.hold(), (None, None, None));
    // never to Review: that stays the merge's and QA's
    let e = call("move_task", json!({"task": "HT-1", "column": "Review"})).await.unwrap_err();
    assert!(e.contains("A board check never moves a card to Review"), "{e}");
}
