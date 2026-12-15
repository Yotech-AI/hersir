//! HT-111 QA: a feature batch end to end in the app, with fake CLIs (never the real ones), a fake gh, and "GitHub" as a local
//! bare repository: the project's clone sends https://github.com/acme/ there and allows no transport but local files, so
//! nothing here reaches the real GitHub.
//! - Making a batch of 3 cards pushes its feature branch to GitHub from main.
//! - Each card's run starts from the feature branch as it is then; when its builder is done, Hersir opens its pull request
//!   into the feature branch and merges it with a merge commit, without QA and without waiting for its CI (a check still
//!   running), and the card waits in Review. The next card can't run before; after, it starts from the updated feature branch.
//! - Once the last card is merged, one QA card "Batch: <name>" is in Testing with every card's acceptance criteria.
//! - QA's fail names a card: that card goes back to its builder on the feature branch; once it is merged again, QA's pass opens
//!   one pull request from the feature branch into main. Its merge on GitHub moves every card of the batch to Deploy together.
// Linux and macOS only: these tests run shell scripts as fake programs, which Windows can't start.
#![cfg(unix)]
use std::path::{Path, PathBuf};
use std::process::Command;

use gizai_core::model::*;
use gizai_core::{batches, comments, projects, settings, tasks, team};
use gizai_lib::AppState;

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude.sh");
const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fixtures");
const LINK: &str = "https://github.com/acme/shop";
const FEATURE: &str = "hersir/batch-website-redesign";

fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git").args(args).current_dir(dir).output().unwrap();
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8(o.stdout).unwrap().trim().to_string()
}

fn tip(repo: &Path, r: &str) -> Option<String> {
    let o = Command::new("git").args(["rev-parse", "--verify", "--quiet", r]).current_dir(repo).output().unwrap();
    o.status.success().then(|| String::from_utf8(o.stdout).unwrap().trim().to_string())
}

fn is_ancestor(repo: &Path, a: &str, b: &str) -> bool {
    Command::new("git").args(["merge-base", "--is-ancestor", a, b]).current_dir(repo).status().unwrap().success()
}

/// A temp folder by its real path, the way git and Hersir report it (on macOS /var/folders is /private/var/folders).
fn real_tempdir() -> tempfile::TempDir {
    tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap()
}

/// Writes an executable script through a child `sh`, so this process never holds it open for writing (ETXTBSY).
fn write_script(path: &Path, script: &str) {
    use std::io::Write;
    let mut sh = Command::new("sh").args(["-c", r#"cat > "$1" && chmod 755 "$1""#, "sh"]).arg(path)
        .stdin(std::process::Stdio::piped()).spawn().unwrap();
    sh.stdin.take().unwrap().write_all(script.as_bytes()).unwrap();
    assert!(sh.wait().unwrap().success(), "can't write {}", path.display());
}

/// "GitHub" (a bare repository under tmp/github) and the project's local clone of https://github.com/acme/shop.
fn github(tmp: &Path) -> (PathBuf, PathBuf) {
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
    (local, bare)
}

/// A fake gh that keeps its pull requests in `dir`, one number per `pr create` (its head, base and state in files), and
/// merges for real: `pr merge` merges the head into the base in "GitHub" with a merge commit. Every check of a pull request
/// is still running (CI is never done), and each call's arguments go to dir/gh-args.
fn fake_gh(dir: &Path, bare: &Path) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let gh = dir.join("gh");
    let script = r#"#!/bin/sh
d='D_DIR'
bare='BARE'
echo "$*" >> "$d/gh-args"
head=""; base=""; prev=""
for a in "$@"; do
  case "$prev" in --head) head="$a" ;; --base) base="$a" ;; esac
  prev="$a"
done
key=$(printf %s "$head" | tr '/' '_')
pr_json() {
  n=$1; h=$(cat "$d/head-$n"); b=$(cat "$d/base-$n"); s=$(cat "$d/state-$n")
  oid=$(git -C "$bare" rev-parse --verify --quiet "refs/heads/$h" || cat "$d/oid-$n")
  [ "$s" = "MERGED" ] && oid=$(cat "$d/oid-$n")
  printf '{"number":%s,"url":"https://github.com/acme/shop/pull/%s","state":"%s","isDraft":false,"isCrossRepository":false,"headRefName":"%s","headRefOid":"%s","baseRefName":"%s","mergeable":"MERGEABLE","mergeStateStatus":"CLEAN","statusCheckRollup":[{"__typename":"CheckRun","name":"ubuntu-24.04","workflowName":"CI","status":"IN_PROGRESS","conclusion":null,"startedAt":"2026-12-15T10:00:00Z","completedAt":null,"detailsUrl":"https://github.com/acme/shop/actions/runs/1/job/2"}]}' "$n" "$n" "$s" "$h" "$oid" "$b"
}
case "$1 $2" in
  "pr list")
    printf '['; sep=""
    if [ -f "$d/prs-$key" ]; then
      for n in $(cat "$d/prs-$key"); do printf '%s' "$sep"; pr_json "$n"; sep=","; done
    fi
    printf ']\n'; exit 0 ;;
  "pr create")
    cat > /dev/null
    n=$(( $(cat "$d/count" 2>/dev/null || echo 0) + 1 )); echo "$n" > "$d/count"
    echo "$head" > "$d/head-$n"; echo "$base" > "$d/base-$n"; echo OPEN > "$d/state-$n"
    git -C "$bare" rev-parse "refs/heads/$head" > "$d/oid-$n"
    echo "$n" >> "$d/prs-$key"
    echo "https://github.com/acme/shop/pull/$n"; exit 0 ;;
  "pr edit")
    cat > /dev/null; echo "https://github.com/acme/shop/pull/$3"; exit 0 ;;
  "pr view")
    case " $* " in *" commits "*) echo '{"commits":[]}'; exit 0 ;; esac
    pr_json "$3"; echo; exit 0 ;;
  "pr merge")
    n=$3; h=$(cat "$d/head-$n"); b=$(cat "$d/base-$n")
    git -C "$bare" rev-parse "refs/heads/$h" > "$d/oid-$n"
    w="$d/work-$n"; rm -rf "$w"
    git clone -q "$bare" "$w" && cd "$w" && git checkout -q "$b" \
      && git -c user.email=t@t -c user.name=t merge -q --no-ff "origin/$h" -m "Merge pull request #$n from acme/$h" \
      && git push -q origin "$b" || { echo "merge failed" >&2; exit 1; }
    echo MERGED > "$d/state-$n"
    echo "Merged pull request #$n"; exit 0 ;;
esac
echo "unknown command: $*" >&2; exit 1
"#.replace("D_DIR", &dir.display().to_string()).replace("BARE", &bare.display().to_string());
    write_script(&gh, &script);
    gh
}

/// A fake `claude` for the QA Agent: it merges the feature branch as just fetched into its worktree first, as "How this run
/// works" tells the batch's QA, then gives run-ok's stream, answering `outcome` with `issues` (JSON strings, plain words).
fn qa_fake(dir: &Path, name: &str, outcome: &str, issue: Option<&str>) -> String {
    let path = dir.join(name);
    let issues = issue.map(|i| format!("\\\\\"{i}\\\\\"")).unwrap_or_default();
    write_script(&path, &format!(r#"#!/usr/bin/env bash
fx='{FIXTURES}'
case " $* " in *" --permission-prompt-tool stdio "*) IFS= read -r _prompt ;;
*" --input-format stream-json "*)
  IFS= read -r _r; cat "$fx/models-init.jsonl"; cat > /dev/null; exit 0 ;;
*) cat > /dev/null ;;
esac
git -c user.email=t@t -c user.name=t merge -q --no-edit 'origin/{FEATURE}' >&2 || exit 1
sed -e 's/ready_for_testing/{outcome}/g' -e 's/\\"issues\\":\[\]/\\"issues\\":[{issues}]/' "$fx/run-ok.jsonl"
exit 0
"#));
    path.to_string_lossy().into_owned()
}

struct T { st: AppState, local: PathBuf, bare: PathBuf, gh: PathBuf, cards: Vec<String>, qa: String, project: String, _tmp: tempfile::TempDir }

impl T {
    fn task(&self, id: &str) -> Task { tasks::get(&self.st.db, id).unwrap() }
    fn gh_calls(&self) -> Vec<String> {
        std::fs::read_to_string(self.gh.join("gh-args")).unwrap_or_default().lines().map(String::from).collect()
    }
    fn feature_tip(&self) -> String { tip(&self.bare, &format!("refs/heads/{FEATURE}")).expect("the feature branch is on GitHub") }
    /// The card's builder runs it (the fake commits twice) and ends with ready_for_testing.
    async fn build(&self, card: &str) -> Result<(), String> {
        gizai_lib::runs::run_once(&self.st, card, None, Some(FAKE.into())).await.map(|_| ())
    }
    /// The branch the card's last run worked on.
    fn branch(&self, card: &str) -> String { self.task(card).branch.unwrap() }
}

async fn setup() -> T {
    let tmp = real_tempdir();
    let st = gizai_lib::test_state(tmp.path());
    let (local, bare) = github(tmp.path());
    let first = gizai_lib::test_task(&st, local.to_str().unwrap(), "backend");
    let project = projects::list(&st.db).unwrap().into_iter().find(|p| p.key == "KADE").unwrap();
    projects::update(&st.db, &st.you_id, &project.id, ProjectInput { name: project.name.clone(), key: project.key.clone(),
        repo_path: project.repo_path.clone(), repo_url: Some(LINK.into()), default_branch: Some("main".into()), ..Default::default() }).unwrap();
    let t0 = tasks::get(&st.db, &first).unwrap();
    let mut cards = vec![first.clone()];
    for title in ["Footer", "Pricing page"] {
        cards.push(tasks::create(&st.db, &st.you_id, TaskInput { project_id: project.id.clone(), title: title.into(), state_id: Some(t0.state_id.clone()),
            label_ids: t0.labels.iter().map(|l| l.id.clone()).collect(), assignee_id: t0.assignee_id.clone(), ..Default::default() }).unwrap());
    }
    for (c, title) in cards.iter().zip(["Header", "Footer", "Pricing page"]) {
        tasks::update(&st.db, &st.you_id, c, TaskPatch { title: Some(title.into()), description_md: Some(format!("The {title}. FAKE_COMMIT_TWICE")),
            acceptance_md: Some(format!("- [ ] The {title} shows")), ..Default::default() }).unwrap();
    }
    let gh = tmp.path().join("gh");
    settings::set(&st.db, "gh_bin", &fake_gh(&gh, &bare).to_string_lossy().to_string()).unwrap();
    // nothing starts by itself: each run here is started by the test
    settings::set(&st.db, "agents_paused", &true).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let qa = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "QA Agent".into(), role_key: "qa".into(), ..Default::default() }).unwrap();
    T { st, local, bare, gh, cards, qa, project: project.id, _tmp: tmp }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_batch_of_3_cards_goes_through_its_feature_branch_to_one_pull_request_into_main_and_deploy() {
    let t = setup().await;
    let main = tip(&t.bare, "refs/heads/main").unwrap();
    let ids: Vec<String> = t.cards.iter().map(|c| t.task(c).identifier).collect();

    // the Coordinator (here: you) makes the batch: its feature branch is on GitHub, made from main
    let b = gizai_lib::batches::create(&t.st, &t.st.you_id, &t.project, "Website redesign", &t.cards).await.unwrap();
    assert_eq!((b.branch.as_str(), b.identifiers()), (FEATURE, ids.clone()));
    assert_eq!(t.feature_tip(), main, "made from main");
    // making it again is refused: the branch is taken
    let again = gizai_lib::batches::create(&t.st, &t.st.you_id, &t.project, "Website redesign", &t.cards).await.unwrap_err();
    assert!(again.contains("is in the batch Website redesign already"), "{again}");

    // the second card can't run before the first is merged into the feature branch
    assert!(t.build(&t.cards[1]).await.is_err(), "it waits for its turn");

    for (i, card) in t.cards.iter().enumerate() {
        let before = t.feature_tip();
        t.build(card).await.unwrap_or_else(|e| panic!("{}: {e}", ids[i]));
        let task = t.task(card);
        let branch = t.branch(card);
        // it started from the feature branch as it was then
        assert!(is_ancestor(&t.bare, &before, &t.feature_tip()));
        // its pull request went into the feature branch and was merged there, without QA and without waiting for CI
        let calls = t.gh_calls();
        assert!(calls.iter().any(|c| c.starts_with("pr create") && c.contains(&format!("--head {branch} --base {FEATURE}"))), "{}: {calls:?}", ids[i]);
        assert!(!calls.iter().any(|c| c.starts_with("pr create") && c.contains(&format!("--head {branch} --base main"))), "{calls:?}");
        assert!(calls.iter().any(|c| c.starts_with("pr merge") && c.contains("--merge --match-head-commit")), "{calls:?}");
        assert!(batches::is_merged(&t.st.db, card).unwrap(), "{} is merged into the feature branch: {:?} {:?}", ids[i], task.hold_reason, task.state_name);
        assert_eq!(task.state_category, "review", "{} skips Testing and waits for the batch", ids[i]);
        assert!(task.hold.is_none(), "{:?}", task.hold_reason);
        assert!(core_runs_of(&t, card).iter().all(|r| r.role_key.as_deref() != Some("qa")), "no QA run of its own");
        let after = t.feature_tip();
        assert_ne!(after, before, "the feature branch moved on");
        assert!(git(&t.bare, &["log", "-1", "--format=%s", &after]).starts_with("Merge pull request #"), "a merge commit");
        let qa_card = batches::get(&t.st.db, &b.id).unwrap().qa_task_id;
        assert_eq!(qa_card.is_some(), i == 2, "the QA card comes only once the last card is merged");
    }

    // the next card started from the updated feature branch: the first card's merge is in the second card's branch
    git(&t.local, &["fetch", "-q", "origin"]);
    let first_merge = git(&t.bare, &["log", "--format=%H", "--merges", "--reverse", FEATURE]).lines().next().unwrap().to_string();
    let third_merge = t.feature_tip();
    assert!(git(&t.bare, &["log", "--format=%s", &third_merge]).contains(&format!("from acme/{}", t.branch(&t.cards[0]))));
    assert!(is_ancestor(&t.bare, &first_merge, &third_merge));

    // one QA card in Testing, with every card's acceptance criteria, on the feature branch
    let qa_card = batches::get(&t.st.db, &b.id).unwrap().qa_task_id.unwrap();
    let q = t.task(&qa_card);
    assert_eq!((q.title.as_str(), q.state_category.as_str(), q.branch.as_deref()), ("Batch: Website redesign", "testing", Some(FEATURE)));
    for (id, title) in ids.iter().zip(["Header", "Footer", "Pricing page"]) {
        assert!(q.acceptance_md.as_deref().unwrap().contains(&format!("### {id}: {title}\n\n- [ ] The {title} shows")), "{:?}", q.acceptance_md);
    }

    // QA fails the batch, naming the footer: it goes back to its builder, the QA card waits in Testing
    let fail = qa_fake(t._tmp.path(), "qa-fail.sh", "qa_fail", Some(&format!("{}: the footer links are dead", ids[1])));
    gizai_lib::runs::run_once(&t.st, &qa_card, Some(t.qa.clone()), Some(fail)).await.unwrap();
    let footer = t.task(&t.cards[1]);
    assert_eq!(footer.state_category, "in_progress", "back to its builder: {:?}", footer.hold_reason);
    assert!(footer.assignee_name.as_deref().is_some_and(|n| n.contains("Backend")), "{:?}", footer.assignee_name);
    assert!(!batches::is_merged(&t.st.db, &t.cards[1]).unwrap());
    assert!(comments::list(&t.st.db, &t.cards[1]).unwrap().iter().any(|c| c.body_md.contains("the footer links are dead")));
    assert_eq!(t.task(&qa_card).state_category, "testing");
    assert_eq!(t.task(&t.cards[0]).state_category, "review", "the header stays merged");
    assert!(no_pull_request_into_main(&t), "{:?}", t.gh_calls());

    // its builder fixes it on the feature branch, and Hersir merges it there again
    t.build(&t.cards[1]).await.unwrap();
    assert!(batches::is_merged(&t.st.db, &t.cards[1]).unwrap(), "{:?}", t.task(&t.cards[1]).hold_reason);
    assert_eq!(t.task(&t.cards[1]).state_category, "review");

    // QA passes: one pull request from the feature branch into main
    let pass = qa_fake(t._tmp.path(), "qa-pass.sh", "qa_pass", None);
    gizai_lib::runs::run_once(&t.st, &qa_card, Some(t.qa.clone()), Some(pass)).await.unwrap();
    let into_main: Vec<String> = t.gh_calls().into_iter().filter(|c| c.starts_with("pr create") && c.contains("--base main")).collect();
    assert_eq!(into_main.len(), 1, "{:?}", t.gh_calls());
    assert!(into_main[0].contains(&format!("--head {FEATURE} --base main")), "{into_main:?}");
    assert_eq!(t.task(&qa_card).state_category, "review");
    for c in &t.cards {
        assert_eq!(t.task(c).state_category, "review", "the cards wait for the batch's merge into main");
    }

    // it is merged on GitHub: the PR check moves the QA card and every card of the batch to Deploy together
    let n = std::fs::read_to_string(t.gh.join("count")).unwrap().trim().to_string();
    std::fs::write(t.gh.join(format!("state-{n}")), "MERGED\n").unwrap();
    gizai_lib::pulls::check(&t.st, &qa_card).await.unwrap();
    for c in t.cards.iter().chain([&qa_card]) {
        assert_eq!(t.task(c).state_category, "deploy", "{}", t.task(c).identifier);
    }
    assert!(batches::get(&t.st.db, &b.id).unwrap().merged_at.is_some());
}

fn core_runs_of(t: &T, card: &str) -> Vec<gizai_core::model::Run> {
    gizai_core::runs::list_for_task(&t.st.db, card).unwrap()
}

fn no_pull_request_into_main(t: &T) -> bool {
    !t.gh_calls().iter().any(|c| c.starts_with("pr create") && c.contains("--base main"))
}

/// A card in no batch works as before: its builder's ready_for_testing takes it to Testing, and no pull request is opened.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_card_in_no_batch_still_goes_to_testing_from_main() {
    let t = setup().await;
    t.build(&t.cards[0]).await.unwrap();
    let task = t.task(&t.cards[0]);
    assert_eq!(task.state_category, "testing");
    assert!(t.gh_calls().iter().all(|c| !c.starts_with("pr create") && !c.starts_with("pr merge")), "{:?}", t.gh_calls());
    assert!(batches::list(&t.st.db, None).unwrap().is_empty());
    assert_eq!(tip(&t.bare, &format!("refs/heads/{FEATURE}")), None);
}

/// The Coordinator's tools: create_batch in its own project makes the batch and pushes its feature branch; a card of another
/// project is refused as any other project's work is, and a card labelled devops with its reason, and nothing changes.
/// add_to_batch and remove_from_batch change the batch, and get_task says which batch a card is in.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_coordinator_makes_a_batch_of_its_own_projects_cards_and_a_devops_card_or_another_projects_is_refused() {
    let t = setup().await;
    gizai_core::coordinator::ensure(&t.st.db, &t.st.you_id, &t.project).unwrap();
    let coord = gizai_core::coordinator::of(&t.st.db, &t.project).unwrap().expect("KADE's Coordinator").actor_id;
    let ids: Vec<String> = t.cards.iter().map(|c| t.task(c).identifier).collect();
    // in the Coordinator's own thread, as its turns call the tools
    let thread = gizai_core::coordinator::thread(&t.st.db, &t.st.you_id, &t.project).unwrap();
    let call = |name: &'static str, args: serde_json::Value| {
        let (st, coord, thread) = (t.st.clone(), coord.clone(), thread.clone());
        async move { gizai_lib::tools::call_in(&st, &coord, Some(&thread), name, args).await }
    };

    // another project's card
    let other = projects::create(&t.st.db, &t.st.you_id, ProjectInput { name: "Other".into(), key: "OTH".into(), ..Default::default() }).unwrap();
    let theirs = tasks::create(&t.st.db, &t.st.you_id, TaskInput { project_id: other, title: "Theirs".into(), ..Default::default() }).unwrap();
    let theirs_id = t.task(&theirs).identifier;
    let e = call("create_batch", serde_json::json!({"project": "KADE", "name": "Website", "cards": [ids[0], theirs_id]})).await.unwrap_err();
    assert!(e.starts_with("create_batch is refused: you coordinate KADE."), "{e}");
    // a devops card
    let label = gizai_core::labels::save(&t.st.db, &t.st.you_id, None, "devops", None).unwrap();
    tasks::set_labels(&t.st.db, &t.st.you_id, &t.cards[2], vec![label]).unwrap();
    let e = call("create_batch", serde_json::json!({"project": "KADE", "name": "Website", "cards": ids})).await.unwrap_err();
    assert!(e.contains(&format!("{} has the label devops: deploy work never goes in a batch", ids[2])) && e.ends_with("Nothing changed."), "{e}");
    assert!(batches::list(&t.st.db, None).unwrap().is_empty());
    assert_eq!(tip(&t.bare, "refs/heads/hersir/batch-website"), None, "no branch pushed");

    // its own cards
    let made = call("create_batch", serde_json::json!({"project": "KADE", "name": "Website", "cards": [ids[0], ids[1]]})).await.unwrap();
    assert_eq!(made["made"]["branch"], "hersir/batch-website", "{made}");
    assert!(tip(&t.bare, "refs/heads/hersir/batch-website").is_some());
    let shown = call("get_task", serde_json::json!({"task": ids[1]})).await.unwrap();
    assert_eq!((shown["task"]["batch"]["name"].as_str(), shown["task"]["batch"]["role"].as_str()), (Some("Website"), Some("card")), "{shown}");
    // add a card, then take one out
    let fresh = tasks::create(&t.st.db, &t.st.you_id, TaskInput { project_id: t.project.clone(), title: "Blog".into(), ..Default::default() }).unwrap();
    let fresh_id = t.task(&fresh).identifier;
    let added = call("add_to_batch", serde_json::json!({"batch": "Website", "task": fresh_id})).await.unwrap();
    assert_eq!(added["batch"]["cards"].as_array().unwrap().len(), 3, "{added}");
    let out = call("remove_from_batch", serde_json::json!({"task": ids[1]})).await.unwrap();
    assert_eq!(out["removed"], ids[1].as_str(), "{out}");
    let left: Vec<String> = batches::find(&t.st.db, None, "Website").unwrap().identifiers();
    assert_eq!(left, [ids[0].clone(), fresh_id]);
}
