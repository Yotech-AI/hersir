//! HT-111 QA: feature batches in gizai-agents. "GitHub" is a local bare repository, so nothing here reaches it.
//! - `worktree::push_new_branch` makes the batch's feature branch on the remote from main as just fetched, never over a branch
//!   the remote has already.
//! - A batch's card starts its worktree from the feature branch as just fetched (`fetch_start` with the feature branch as the
//!   base, as `batches::project_for` gives it): the first card from main's commit, the next from the feature branch after the
//!   first card was merged into it, not from main.
//! - "How this run works" for a batch's builder says to run the tests of the part it changed and the build before it pushes,
//!   and to say so in its result; for the batch's QA card, to merge the feature branch and main, check every card's criteria
//!   and name the card each issue comes from. A card in no batch's prompt is unchanged.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use gizai_agents::connection::PushOver;
use gizai_agents::prompt::{self, BatchRun};
use gizai_agents::worktree;

const FEATURE: &str = "hersir/batch-website-redesign";
const MINUTE: Duration = Duration::from_secs(60);

fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git").args(args).current_dir(dir).output().unwrap();
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8(o.stdout).unwrap().trim().to_string()
}

fn commit(dir: &Path, subject: &str) -> String {
    git(dir, &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "--allow-empty", "-m", subject]);
    git(dir, &["rev-parse", "HEAD"])
}

struct Repos { tmp: tempfile::TempDir, bare: PathBuf, repo: PathBuf, main: String }

impl Repos {
    fn to(&self) -> String { self.bare.to_string_lossy().to_string() }
    fn remote_tip(&self, branch: &str) -> Option<String> {
        let o = Command::new("git").args(["rev-parse", "--verify", "--quiet", &format!("refs/heads/{branch}")]).current_dir(&self.bare).output().unwrap();
        o.status.success().then(|| String::from_utf8(o.stdout).unwrap().trim().to_string())
    }
}

/// A remote with main (one commit), and the project's clone of it, with origin.
fn repos() -> Repos {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("src");
    std::fs::create_dir(&src).unwrap();
    git(&src, &["init", "-q", "-b", "main"]);
    let main = commit(&src, "init");
    let bare = tmp.path().join("remote.git");
    git(tmp.path(), &["clone", "-q", "--bare", src.to_str().unwrap(), bare.to_str().unwrap()]);
    let repo = tmp.path().join("repo");
    git(tmp.path(), &["clone", "-q", bare.to_str().unwrap(), repo.to_str().unwrap()]);
    Repos { tmp, bare, repo, main }
}

#[test]
fn the_feature_branch_is_made_from_main_once_and_each_card_starts_from_it_as_it_is_then() {
    let r = repos();
    let url = r.to();
    // the project's main branch just fetched, then the feature branch from it
    let main_ref = worktree::fetch_start(&r.repo, Some("origin"), &url, "main", MINUTE).unwrap();
    worktree::push_new_branch(&r.repo, &r.to(), &main_ref, FEATURE, &PushOver::Ssh).unwrap();
    assert_eq!(r.remote_tip(FEATURE).as_deref(), Some(r.main.as_str()), "made from main");
    // never over one the remote has
    let e = worktree::push_new_branch(&r.repo, &r.to(), &main_ref, FEATURE, &PushOver::Ssh).unwrap_err().to_string();
    assert!(e.contains(&format!("{FEATURE} is on")) && e.contains("already"), "{e}");
    // main moves on meanwhile: the batch's cards still start from the feature branch
    let other = r.tmp.path().join("other");
    git(r.tmp.path(), &["clone", "-q", r.bare.to_str().unwrap(), other.to_str().unwrap()]);
    commit(&other, "main moved on");
    git(&other, &["push", "-q", "origin", "HEAD:main"]);

    // the first card starts from the feature branch just fetched
    let base = r.tmp.path().join("wt");
    let start = worktree::fetch_start(&r.repo, Some("origin"), &url, FEATURE, MINUTE).unwrap();
    let one = worktree::ensure_on(&r.repo, &base, "KADE-1", "hersir/kade-1-header", &start).unwrap();
    assert_eq!(git(&one.path, &["rev-parse", "HEAD"]), r.main, "from the feature branch, not from main as it is now");

    // the first card is merged into the feature branch (on GitHub): the next card starts from it as it is then
    git(&other, &["fetch", "-q", "origin"]);
    git(&other, &["checkout", "-q", "-b", "feature", &format!("origin/{FEATURE}")]);
    let merged = commit(&other, "Merge pull request #1 from acme/hersir/kade-1-header");
    git(&other, &["push", "-q", "origin", &format!("HEAD:{FEATURE}")]);
    let start = worktree::fetch_start(&r.repo, Some("origin"), &url, FEATURE, MINUTE).unwrap();
    let two = worktree::ensure_on(&r.repo, &base, "KADE-2", "hersir/kade-2-footer", &start).unwrap();
    assert_eq!(git(&two.path, &["rev-parse", "HEAD"]), merged, "the next card starts from the updated feature branch");
    assert!(two.created);
}

#[test]
fn a_batch_option_like_remote_or_a_branch_of_another_repository_is_refused() {
    let r = repos();
    let e = worktree::push_new_branch(&r.repo, "--upload-pack=touch /tmp/x", "main", FEATURE, &PushOver::Ssh).unwrap_err().to_string();
    assert!(e.contains(&format!("Couldn't push {FEATURE}:")) && e.contains("which git reads as an option"), "{e}");
    let e = worktree::push_new_branch(&r.repo, &r.to(), "no-such-branch", FEATURE, &PushOver::Ssh).unwrap_err().to_string();
    assert!(e.contains("no-such-branch isn't in"), "{e}");
    assert_eq!(r.remote_tip(FEATURE), None, "nothing pushed");
}

fn run(qa: bool) -> BatchRun {
    BatchRun { name: "Website redesign".into(), branch: FEATURE.into(), cards: vec!["KADE-1".into(), "KADE-2".into(), "KADE-3".into()], qa,
               from: format!("origin/{FEATURE}"), main: "origin/main".into() }
}

#[test]
fn a_batch_builder_hears_to_run_the_tests_of_its_part_and_the_build_and_to_say_so() {
    let base = "# Task\n\nDo it.\n\n## How this run works\n\n- Commit as you go.\n";
    assert_eq!(prompt::with_batch(base, None), base, "a card in no batch: unchanged");
    let p = prompt::with_batch(base, Some(&run(false)));
    assert!(p.starts_with(base.trim_end()), "{p}");
    let how = &p[p.find("## How this run works").unwrap()..];
    assert_eq!(p.matches("## How this run works").count(), 1, "one section: {p}");
    assert!(how.contains("This card is in the batch Website redesign (KADE-1, KADE-2 and KADE-3)"), "{how}");
    assert!(how.contains(&format!("starts from the batch's feature branch `{FEATURE}`")) && how.contains("no QA run tests it on its own"), "{how}");
    assert!(how.contains("before you end with ready_for_testing, run the tests of the part you changed and the build yourself"), "{how}");
    assert!(how.contains("Say in your summary which tests and which build you ran and how they ended"), "{how}");
    assert!(how.contains(&format!("Hersir merges your pull request into `{FEATURE}`")), "{how}");
    // a prompt without the section gets it
    let p = prompt::with_batch("# Task\n", Some(&run(false)));
    assert!(p.contains("\n## How this run works\n\n- This card is in the batch"), "{p}");
}

#[test]
fn the_batch_qa_card_hears_to_merge_main_check_every_card_and_name_the_card_of_each_issue() {
    let lines = prompt::batch_lines(&run(true));
    let all = lines.join("\n");
    assert!(all.contains("This card tests the batch Website redesign: KADE-1, KADE-2 and KADE-3"), "{all}");
    assert!(all.contains(&format!("First merge `origin/{FEATURE}`")) && all.contains("then `origin/main`"), "{all}");
    assert!(all.contains("check every card's acceptance criteria"), "{all}");
    assert!(all.contains(&format!("qa_pass: Hersir opens one pull request from `{FEATURE}` into main")), "{all}");
    assert!(all.contains("start each issue with the card it comes from, like \"KADE-1: …\""), "{all}");
    assert!(!all.contains("ready_for_testing"), "QA's lines aren't the builder's: {all}");
}
