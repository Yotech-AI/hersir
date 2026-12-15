//! HT-83 QA: every card in Review waits for you, whoever made it; a merge the PR check finds leaves one line in the main chat.
//! - A card the HT Coordinator made reaches Review (QA's pass, assigned to the Coordinator as `workflow::reviewer` says):
//!   `waiting()` lists it as review, the status bar counts it, and the desktop notification says it waits for your review.
//!   A card in Review of another person, and one in Deploy of an agent, count nowhere.
//! - The merged line (`check_blocking` after `pulls::merged`): "HT Coordinator merged HT-1 · #459" when the Coordinator
//!   merged it (`pulls::note_merged_by`), "HT-1 was merged on GitHub · #459" when no one in Hersir did, none when you did
//!   (HT-12's "You merged HT-1" stays the one line), one line also when a later round sees the merge again, and nothing
//!   without a main chat. Its meta word for word as the card's contract.
//! "GitHub" is a local bare repository and gh a fake that answers `pr list --head <branch>` from a file, so nothing here
//! reaches GitHub.
use std::path::{Path, PathBuf};
use std::process::Command;

use gizai_core::model::*;
use gizai_core::{chat, coordinator, projects, runs, settings, tasks, team, workflow};
use gizai_lib::AppState;
use gizai_lib::status_bar::status_bar;
use gizai_lib::waiting;
use serde_json::{Value, json};

/// Hersir with the Chief and its main chat (unless `main` is false); nothing starts on a card that moves.
fn hersir(dir: &Path, main: bool) -> (AppState, Option<String>) {
    let st = gizai_lib::test_state(dir);
    settings::set(&st.db, "agents_paused", &true).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let lead = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    let thread = main.then(|| chat::main_thread(&st.db, &st.you_id, &lead).unwrap().0);
    (st, thread)
}

fn column(st: &AppState, category: &str) -> String {
    team::get(&st.db, &team::list(&st.db).unwrap()[0].id).unwrap().states.into_iter().find(|s| s.category == category).unwrap().id
}

/// The project's own Coordinator ("<KEY> Coordinator"), as Hersir makes it.
fn coordinator_of(st: &AppState, project: &str) -> String {
    coordinator::ensure(&st.db, &st.you_id, project).unwrap();
    coordinator::of(&st.db, project).unwrap().expect("the project's Coordinator").actor_id
}

/// The system lines of `thread`: (text, meta).
fn notes(st: &AppState, thread: &str) -> Vec<(String, Value)> {
    chat::messages(&st.db, thread).unwrap().into_iter().filter(|m| m.role == "system")
        .map(|m| (m.body_md.unwrap_or_default(), m.meta.unwrap_or(Value::Null))).collect()
}

// ---- a card the HT Coordinator made, in Review ----

#[tokio::test]
async fn a_card_the_ht_coordinator_made_reaches_review_and_waiting_lists_it_the_status_bar_counts_it_and_a_notification_says_it_waits_for_your_review() {
    let tmp = tempfile::tempdir().unwrap();
    let (st, _) = hersir(tmp.path(), true);
    let ht = projects::create(&st.db, &st.you_id, ProjectInput { name: "Hersir trimmed".into(), key: "HT".into(), ..Default::default() }).unwrap();
    let coordinator = coordinator_of(&st, &ht);
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let qa = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "QA Agent".into(), role_key: "qa".into(), ..Default::default() }).unwrap();
    let anna = gizai_core::users::create(&st.db, &st.you_id, "Anna", None).unwrap();

    // Anna's card in Review and an agent's in Deploy: neither waits for you
    tasks::create(&st.db, &st.you_id, TaskInput { project_id: ht.clone(), title: "Anna reviews this".into(), state_id: Some(column(&st, "review")),
        assignee_id: Some(anna.clone()), ..Default::default() }).unwrap();
    tasks::create(&st.db, &st.you_id, TaskInput { project_id: ht.clone(), title: "Release notes".into(), state_id: Some(column(&st, "deploy")),
        assignee_id: Some(coordinator.clone()), ..Default::default() }).unwrap();
    assert_eq!(waiting::waiting(&st).await.unwrap(), vec![], "nothing waits for you yet");
    assert!(gizai_lib::notifications::inbox(&st.db, &st.you_id).unwrap().is_empty());

    // the Coordinator makes a card; QA passes it and it goes to Review, assigned to the Coordinator (its creator)
    let card = tasks::create(&st.db, &coordinator, TaskInput { project_id: ht.clone(), title: "Pull request rows get conflicts".into(),
        state_id: Some(column(&st, "testing")), ..Default::default() }).unwrap();
    let r = runs::create(&st.db, &qa, &card, "qa", "S1", "/tmp", "/tmp", "hersir/ht-3", "/tmp/l1").unwrap();
    workflow::apply_outcome(&st.db, &r, Some(&Outcome { outcome: "qa_pass".into(), summary: "All good".into(), issues: vec![] })).unwrap();
    let t = tasks::get(&st.db, &card).unwrap();
    assert_eq!((t.state_category.as_str(), t.assignee_name.as_deref()), ("review", Some("HT Coordinator")));

    let got = waiting::waiting(&st).await.unwrap();
    let v = serde_json::to_value(&got).unwrap();
    assert_eq!(v, json!([{"id": format!("review:{card}"), "kind": "review", "project": {"id": ht, "name": "Hersir trimmed"},
        "card": {"id": t.identifier, "title": "Pull request rows get conflicts"}, "title": "Hersir trimmed is ready for your review", "since": t.updated_at,
        // HT-70: its card as a link, without a pull request (the project has no repository)
        "links": [{"card": {"id": t.identifier, "title": "Pull request rows get conflicts"}, "pullRequest": null}]}]),
        "listed as review, and only it");

    let bar = status_bar(&st).unwrap();
    let chip = bar.iter().find(|s| s.project.id == ht).unwrap();
    assert_eq!((chip.state.as_str(), chip.waiting), ("review", 1), "the status bar counts it");

    let inbox = gizai_lib::notifications::inbox(&st.db, &st.you_id).unwrap();
    let titles: Vec<&str> = inbox.iter().map(|i| i.notice.title.as_str()).collect();
    assert_eq!(titles, [format!("{} waits for your review", t.identifier)], "the desktop notification");
    assert_eq!((inbox[0].notice.body.as_str(), inbox[0].notice.route.as_str()), ("Pull request rows get conflicts", format!("#/task/{card}").as_str()));
}

// ---- the merged line ----

const ID: &[&str] = &["-c", "user.email=t@t", "-c", "user.name=t", "-c", "commit.gpgsign=false"];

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

/// A fake gh: each call's arguments go to dir/gh-args; `pr list ... --head <branch>` answers with dir/head.json.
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

/// Project HT at https://github.com/acme/hersir (its local clone, with main) and card HT-1 in Review on branch
/// hersir/ht-1-x with a commit of its own, following pull request #459, which gh lists as merged.
struct Merge { st: AppState, main: Option<String>, card: String, url: String, tip: String, coordinator: String }

#[cfg(unix)]
fn merge(dir: &Path, main: bool) -> Merge {
    let (st, main) = hersir(dir, main);
    let gh = dir.join("gh");
    settings::set(&st.db, "gh_bin", &fake_gh(&gh).to_string_lossy().to_string()).unwrap();
    let local = dir.join("local");
    std::fs::create_dir(&local).unwrap();
    git(&local, &["init", "-q", "-b", "main"]);
    git(&local, &["commit", "-q", "--allow-empty", "-m", "init"]);
    let branch = "hersir/ht-1-x";
    let tree = git(&local, &["rev-parse", "main^{tree}"]);
    let tip = git(&local, &["commit-tree", &tree, "-p", "main", "-m", "the card's work"]);
    git(&local, &["update-ref", &format!("refs/heads/{branch}"), &tip]);
    let ht = projects::create(&st.db, &st.you_id, ProjectInput { name: "Hersir trimmed".into(), key: "HT".into(),
        repo_path: Some(local.to_string_lossy().into()), repo_url: Some("https://github.com/acme/hersir".into()), default_branch: Some("main".into()),
        ..Default::default() }).unwrap();
    let coordinator = coordinator_of(&st, &ht);
    let card = tasks::create(&st.db, &coordinator, TaskInput { project_id: ht, title: "Rows get conflicts".into(), state_id: Some(column(&st, "review")),
        assignee_id: Some(coordinator.clone()), ..Default::default() }).unwrap();
    st.db.write(None, |w| { w.conn().execute("UPDATE tasks SET branch=?2 WHERE id=?1", [card.as_str(), branch])?; Ok(()) }).unwrap();
    let url = "https://github.com/acme/hersir/pull/459".to_string();
    gizai_core::pulls::record(&st.db, None, &card, &url, "open", false).unwrap();
    std::fs::write(gh.join("head.json"), json!([{"number": 459, "url": url, "state": "MERGED", "isDraft": false, "headRefName": branch,
        "headRefOid": tip, "mergeCommit": null}]).to_string()).unwrap();
    assert_eq!(tasks::get(&st.db, &card).unwrap().identifier, "HT-1");
    Merge { st, main, card, url, tip, coordinator }
}

#[cfg(unix)]
impl Merge {
    /// Check now on the card, as after a merge (`after_merge`) or when you open it: the PR check's `check_blocking`.
    async fn check(&self) {
        gizai_lib::pulls::check(&self.st, &self.card).await.unwrap();
    }
    fn lines(&self) -> Vec<(String, Value)> {
        notes(&self.st, self.main.as_ref().unwrap())
    }
    /// The card is back in Review following the same pull request as open, so the next check sees the same merge again.
    fn again(&self) {
        tasks::move_to(&self.st.db, &self.st.you_id, &self.card, &column(&self.st, "review"), "b1").unwrap();
        gizai_core::pulls::record(&self.st.db, None, &self.card, &self.url, "open", false).unwrap();
    }
}

/// A temp folder by its real path, the way git and Hersir report it (on macOS /var/folders is /private/var/folders).
fn real_tempdir() -> tempfile::TempDir {
    tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap()
}

// Linux and macOS only: the fake gh is a shell script, which Windows can't start.
#[cfg(unix)]
#[tokio::test]
async fn a_coordinators_merge_leaves_one_line_with_its_name_and_the_meta_of_the_contract_also_when_a_later_round_sees_it_again() {
    let tmp = real_tempdir();
    let m = merge(tmp.path(), true);
    // HT Coordinator merged it (merge_pull_request's after_merge notes that before its Check now)
    gizai_core::pulls::note_merged_by(&m.st.db, &m.coordinator, &m.card, &m.url, &m.tip).unwrap();
    m.check().await;
    let t = tasks::get(&m.st.db, &m.card).unwrap();
    assert_eq!((t.state_name.as_str(), t.pr_state.as_deref()), ("Deploy", Some("merged")), "the PR check moved it on");
    assert_eq!(m.lines(), vec![("HT Coordinator merged HT-1 · #459".to_string(),
        json!({"kind": "merged", "card": m.card, "identifier": "HT-1", "number": 459, "url": m.url, "provider": "github", "by": "HT Coordinator"}))]);
    let msg = chat::messages(&m.st.db, m.main.as_ref().unwrap()).unwrap().into_iter().find(|x| x.body_md.as_deref() == Some("HT Coordinator merged HT-1 · #459")).unwrap();
    assert_eq!(msg.role, "system", "a note only you see, as HT-12's \"You merged\"");

    // a later check of the card (in Deploy now) and a round that sees the same merge again: still one line
    m.check().await;
    m.again();
    m.check().await;
    assert_eq!(tasks::get(&m.st.db, &m.card).unwrap().state_name, "Deploy", "the round did see the merge again");
    assert_eq!(m.lines().len(), 1, "{:?}", m.lines());
    gizai_lib::pulls::check_all(&m.st).await;
    assert_eq!(m.lines().len(), 1, "{:?}", m.lines());
}

#[cfg(unix)]
#[tokio::test]
async fn a_merge_on_github_leaves_one_line_that_says_so_with_by_null() {
    let tmp = real_tempdir();
    let m = merge(tmp.path(), true);
    m.check().await;
    assert_eq!(tasks::get(&m.st.db, &m.card).unwrap().state_name, "Deploy");
    assert_eq!(m.lines(), vec![("HT-1 was merged on GitHub · #459".to_string(),
        json!({"kind": "merged", "card": m.card, "identifier": "HT-1", "number": 459, "url": m.url, "provider": "github", "by": null}))]);
    m.again();
    m.check().await;
    assert_eq!(m.lines().len(), 1, "the same merge seen twice: {:?}", m.lines());
}

#[cfg(unix)]
#[tokio::test]
async fn your_own_merge_in_hersir_adds_no_second_line_to_ht12s_you_merged() {
    let tmp = real_tempdir();
    let m = merge(tmp.path(), true);
    // Merge under Waiting for you: Hersir merges as you, then its block's line
    gizai_core::pulls::note_merged_by(&m.st.db, &m.st.you_id, &m.card, &m.url, &m.tip).unwrap();
    m.check().await;
    waiting::done(&m.st, &m.card, "merged").unwrap();
    assert_eq!(tasks::get(&m.st.db, &m.card).unwrap().state_name, "Deploy");
    assert_eq!(m.lines().into_iter().map(|(t, _)| t).collect::<Vec<_>>(), ["You merged HT-1"]);
    m.again();
    m.check().await;
    assert_eq!(m.lines().len(), 1, "{:?}", m.lines());
}

#[cfg(unix)]
#[tokio::test]
async fn without_a_main_chat_a_merge_writes_no_line_and_makes_no_chat() {
    let tmp = real_tempdir();
    let m = merge(tmp.path(), false);
    gizai_core::pulls::note_merged_by(&m.st.db, &m.coordinator, &m.card, &m.url, &m.tip).unwrap();
    m.check().await;
    assert_eq!(tasks::get(&m.st.db, &m.card).unwrap().state_name, "Deploy", "the merge still moves the card");
    assert_eq!(chat::main_thread_id(&m.st.db).unwrap(), None, "no chat made for it");
    let lines: i64 = m.st.db.read(|c| Ok(c.query_row("SELECT count(*) FROM chat_messages", [], |r| r.get(0))?)).unwrap();
    assert_eq!(lines, 0);
}
