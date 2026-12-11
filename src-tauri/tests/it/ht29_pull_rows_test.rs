//! HT-29 QA: the pull request rows under a Chief answer (`pull_requests_for`, `pulls::rows_for`): a row for each card the
//! answer links that has a pull request, in the answer's order and each once, by identifier or id; its title, number, branch
//! and base, QA's latest verdict, lines, files, checks and state. gh is a fake that answers `gh pr view <n>` from a file
//! per pull request and writes down every call, so nothing here reaches GitHub. GitHub is asked about the first five rows
//! only, with one light `pr view` each, kept a while; a merge the PR check saved on the card wins over what gh said; a
//! Bitbucket pull request and one gh couldn't say show what Hersir knows, with the project's main branch as base.
// Linux and macOS only: the fake gh is a shell script, which Windows can't start.
#![cfg(unix)]
use std::path::{Path, PathBuf};
use std::process::Command;

use gizai_core::model::{AgentInput, Outcome, ProjectInput, TaskInput};
use gizai_lib::pulls::{self, PullRow};
use serde_json::{Value, json};

/// The fields the chat's rows ask gh for, word for word.
const SUMMARY: &str = "number,url,state,isDraft,headRefName,baseRefName,additions,deletions,changedFiles,statusCheckRollup";

/// Writes an executable script through a child `sh`, so this process never holds it open for writing (ETXTBSY).
fn write_script(path: &Path, script: &str) {
    use std::io::Write;
    let mut sh = Command::new("sh").args(["-c", r#"cat > "$1" && chmod 755 "$1""#, "sh"]).arg(path)
        .stdin(std::process::Stdio::piped()).spawn().unwrap();
    sh.stdin.take().unwrap().write_all(script.as_bytes()).unwrap();
    assert!(sh.wait().unwrap().success(), "can't write {}", path.display());
}

/// A fake gh: each call's arguments go to dir/gh-args; `pr view <n>` answers with dir/view-<n>.json, and fails like gh
/// without it.
fn fake_gh(dir: &Path) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let gh = dir.join("gh");
    write_script(&gh, &format!(r#"#!/bin/sh
d='{d}'
echo "$*" >> "$d/gh-args"
if [ "$1 $2" = "pr view" ] && [ -f "$d/view-$3.json" ]; then cat "$d/view-$3.json"; exit 0; fi
echo "GraphQL: Could not resolve to a PullRequest with the number of $3." >&2; exit 1
"#, d = dir.display()));
    gh
}

fn real_tempdir() -> tempfile::TempDir {
    let base = std::env::temp_dir().canonicalize().unwrap();
    tempfile::tempdir_in(base).unwrap()
}

struct Hub { st: gizai_lib::AppState, gh: PathBuf, tmp: tempfile::TempDir, qa: String }

impl Hub {
    fn new() -> Hub {
        let tmp = real_tempdir();
        let st = gizai_lib::test_state(tmp.path());
        let gh = tmp.path().join("gh");
        gizai_core::settings::set(&st.db, "gh_bin", &fake_gh(&gh).to_string_lossy().to_string()).unwrap();
        // nothing starts on a card that moves
        gizai_core::settings::set(&st.db, "agents_paused", &true).unwrap();
        let team = gizai_core::team::list(&st.db).unwrap()[0].id.clone();
        let qa = gizai_core::team::add_agent(&st.db, &st.you_id, &team, AgentInput { name: "QA Agent".into(), role_key: "qa".into(), ..Default::default() }).unwrap();
        Hub { st, gh, tmp, qa }
    }

    /// Project `key` at `link` (GitHub or Bitbucket), with a local folder and `main` as its main branch.
    fn project(&self, key: &str, link: &str) -> String {
        let local = self.tmp.path().join(format!("local-{key}"));
        std::fs::create_dir_all(&local).unwrap();
        gizai_core::projects::create(&self.st.db, &self.st.you_id, ProjectInput { name: key.to_lowercase(), key: key.into(),
            repo_path: Some(local.to_string_lossy().into()), repo_url: Some(link.into()), default_branch: Some("main".into()), ..Default::default() }).unwrap()
    }

    /// A card of `project` with branch `branch`, its id and identifier; with `pr`, it follows that pull request in `state`.
    fn card(&self, project: &str, title: &str, branch: &str, pr: Option<(&str, &str)>) -> (String, String) {
        let id = gizai_core::tasks::create(&self.st.db, &self.st.you_id, TaskInput { project_id: project.into(), title: title.into(), ..Default::default() }).unwrap();
        self.st.db.write(None, |w| { w.conn().execute("UPDATE tasks SET branch=?2 WHERE id=?1", [id.as_str(), branch])?; Ok(()) }).unwrap();
        if let Some((url, state)) = pr {
            gizai_core::pulls::record(&self.st.db, None, &id, url, state, false).unwrap();
        }
        let identifier = gizai_core::tasks::get(&self.st.db, &id).unwrap().identifier;
        (id, identifier)
    }

    /// QA's verdict on the card (a QA run that ended with `outcome`).
    fn qa(&self, task: &str, outcome: &str, n: usize) {
        let r = gizai_core::runs::create(&self.st.db, &self.qa, task, "qa", &format!("S{n}"), "/tmp", "/tmp", "b", &format!("/tmp/l{n}")).unwrap();
        gizai_core::workflow::apply_outcome(&self.st.db, &r, Some(&Outcome { outcome: outcome.into(), summary: "".into(), issues: vec![] })).unwrap();
    }

    /// gh's answer for pull request `number`.
    fn view(&self, number: u64, v: Value) {
        std::fs::write(self.gh.join(format!("view-{number}.json")), v.to_string()).unwrap();
    }

    fn calls(&self) -> Vec<String> {
        std::fs::read_to_string(self.gh.join("gh-args")).unwrap_or_default().lines().map(String::from).collect()
    }

    async fn rows(&self, cards: &[&str]) -> Vec<PullRow> {
        pulls::rows_for(&self.st, &cards.iter().map(|c| c.to_string()).collect::<Vec<_>>()).await.unwrap()
    }
}

/// gh's answer with the summary's fields; `checks` as gh's statusCheckRollup.
fn summary(number: u64, state: &str, draft: bool, branch: &str, base: &str, lines: (u64, u64, u64), checks: Value) -> Value {
    json!({"number": number, "url": format!("https://github.com/acme/shop/pull/{number}"), "state": state, "isDraft": draft,
           "headRefName": branch, "baseRefName": base, "additions": lines.0, "deletions": lines.1, "changedFiles": lines.2,
           "statusCheckRollup": checks})
}
fn run(status: &str, conclusion: &str) -> Value {
    json!({"__typename": "CheckRun", "name": "test", "workflowName": "CI", "status": status, "conclusion": conclusion})
}
const PR: &str = "https://github.com/acme/shop/pull/";

#[tokio::test]
async fn a_row_has_the_title_number_branch_and_base_qas_verdict_lines_files_checks_and_state_as_gh_and_hersir_say() {
    let h = Hub::new();
    let p = h.project("SHOP", "https://github.com/acme/shop");
    let (id, ident) = h.card(&p, "Retry webhook deliveries with back-off", "hersir/retry-webhooks", Some((&format!("{PR}212"), "open")));
    h.qa(&id, "qa_pass", 1);
    h.view(212, summary(212, "OPEN", false, "hersir/retry-webhooks", "release", (182, 40, 6), json!([run("COMPLETED", "SUCCESS"), run("IN_PROGRESS", "")])));

    let rows = h.rows(&[&ident]).await;
    assert_eq!(rows, vec![PullRow {
        task_id: id.clone(), identifier: ident.clone(), title: "Retry webhook deliveries with back-off".into(), url: format!("{PR}212"),
        number: Some(212), branch: "hersir/retry-webhooks".into(), base: "release".into(), state: "open".into(),
        checks: Some("running".into()), qa: Some("passed".into()), additions: Some(182), deletions: Some(40), files: Some(6),
    }]);
    assert_eq!(h.calls(), vec![format!("pr view 212 --repo acme/shop --json {SUMMARY}")], "one light pr view with the summary's fields");

    // the window gets it in camelCase, as src/types.ts's PullRow reads it
    let v = serde_json::to_value(&rows[0]).unwrap();
    let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort();
    assert_eq!(keys, ["additions", "base", "branch", "checks", "deletions", "files", "identifier", "number", "qa", "state", "taskId", "title", "url"]);
}

#[tokio::test]
async fn only_cards_with_a_pull_request_get_a_row_in_the_answers_order_each_once_by_identifier_or_id() {
    let h = Hub::new();
    let p = h.project("SHOP", "https://github.com/acme/shop");
    let (a_id, a) = h.card(&p, "A", "hersir/a", Some((&format!("{PR}1"), "open")));
    let (_, b) = h.card(&p, "B without a pull request", "hersir/b", None);
    let (_, c) = h.card(&p, "C", "hersir/c", Some((&format!("{PR}3"), "open")));
    h.view(1, summary(1, "OPEN", false, "hersir/a", "main", (1, 0, 1), json!([])));
    h.view(3, summary(3, "OPEN", false, "hersir/c", "main", (1, 0, 1), json!([])));

    let rows = h.rows(&[&c, &b, "NOPE-9", &a, &a_id, &format!(" {} ", c.to_lowercase())]).await;
    assert_eq!(rows.iter().map(|r| r.identifier.as_str()).collect::<Vec<_>>(), [c.as_str(), a.as_str()]);
    assert_eq!(rows[1].checks, None, "no checks: nothing to tell");
    assert_eq!(rows[1].qa, None, "before QA's first verdict");
    assert!(h.rows(&[&b, "NOPE-9"]).await.is_empty());
    assert!(h.rows(&[]).await.is_empty());
}

#[tokio::test]
async fn the_state_is_merged_closed_or_draft_as_gh_says_and_a_merge_the_pr_check_saved_wins_at_once() {
    let h = Hub::new();
    let p = h.project("SHOP", "https://github.com/acme/shop");
    let (_, merged) = h.card(&p, "Merged on GitHub", "hersir/m", Some((&format!("{PR}10"), "open")));
    let (_, draft) = h.card(&p, "A draft", "hersir/d", Some((&format!("{PR}11"), "open")));
    let (_, closed) = h.card(&p, "Closed", "hersir/c", Some((&format!("{PR}12"), "open")));
    let (saved_id, saved) = h.card(&p, "Saved as merged", "hersir/s", Some((&format!("{PR}13"), "open")));
    h.view(10, summary(10, "MERGED", false, "hersir/m", "main", (5, 1, 2), json!([run("COMPLETED", "SUCCESS")])));
    h.view(11, summary(11, "OPEN", true, "hersir/d", "main", (5, 1, 2), json!([run("COMPLETED", "FAILURE"), run("IN_PROGRESS", "")])));
    h.view(12, summary(12, "CLOSED", false, "hersir/c", "main", (5, 1, 2), json!([])));
    h.view(13, summary(13, "OPEN", false, "hersir/s", "main", (5, 1, 2), json!([run("IN_PROGRESS", "")])));

    let state = |rows: &[PullRow]| rows.iter().map(|r| (r.identifier.clone(), r.state.clone(), r.checks.clone())).collect::<Vec<_>>();
    let s = |i: &str, st: &str, c: Option<&str>| (i.to_string(), st.to_string(), c.map(String::from));
    let rows = h.rows(&[&merged, &draft, &closed, &saved]).await;
    assert_eq!(state(&rows), vec![s(&merged, "merged", Some("passed")), s(&draft, "draft", Some("failed")), s(&closed, "closed", None),
                                  s(&saved, "open", Some("running"))]);

    // the PR check saw the merge and saved it on the card: the row says merged now, though gh's answer is kept a while
    gizai_core::pulls::record(&h.st.db, None, &saved_id, &format!("{PR}13"), "merged", false).unwrap();
    let before = h.calls().len();
    let rows = h.rows(&[&saved]).await;
    assert_eq!(rows[0].state, "merged");
    assert_eq!(h.calls().len(), before, "gh isn't asked again for it within the minute");
}

#[tokio::test]
async fn gh_is_asked_once_and_its_answer_kept_while_merged_or_closed_and_a_while_while_open() {
    let h = Hub::new();
    let p = h.project("SHOP", "https://github.com/acme/shop");
    let (_, open) = h.card(&p, "Open", "hersir/o", Some((&format!("{PR}20"), "open")));
    let (_, merged) = h.card(&p, "Merged", "hersir/m", Some((&format!("{PR}21"), "open")));
    h.view(20, summary(20, "OPEN", false, "hersir/o", "main", (3, 3, 1), json!([run("COMPLETED", "SUCCESS")])));
    h.view(21, summary(21, "MERGED", false, "hersir/m", "main", (3, 3, 1), json!([])));
    h.rows(&[&open, &merged]).await;
    assert_eq!(h.calls().len(), 2);
    // every answer that links the cards asks again after each change to a card: the same answer serves
    h.view(20, summary(20, "OPEN", false, "hersir/o", "main", (300, 3, 9), json!([run("COMPLETED", "SUCCESS")])));
    let rows = h.rows(&[&open, &merged, &open]).await;
    assert_eq!(h.calls().len(), 2, "{:?}", h.calls());
    assert_eq!(rows[0].additions, Some(3), "the kept answer, within five minutes");
}

#[tokio::test]
async fn github_is_asked_about_the_first_five_rows_only_and_the_rest_show_what_hersir_knows() {
    let h = Hub::new();
    let p = h.project("SHOP", "https://github.com/acme/shop");
    let mut cards = vec![];
    for n in 1..=7u64 {
        let (_, ident) = h.card(&p, &format!("Card {n}"), &format!("hersir/c{n}"), Some((&format!("{PR}{n}"), if n == 7 { "merged" } else { "open" })));
        h.view(n, summary(n, "OPEN", false, &format!("hersir/c{n}"), "develop", (n, n, n), json!([])));
        cards.push(ident);
    }
    let refs: Vec<&str> = cards.iter().map(String::as_str).collect();
    let rows = h.rows(&refs).await;
    assert_eq!(rows.len(), 7);
    assert_eq!(h.calls().iter().map(|c| c.split(' ').nth(2).unwrap().to_string()).collect::<Vec<_>>(), ["1", "2", "3", "4", "5"]);
    assert_eq!(pulls::ROWS_ASKED, 5);
    assert_eq!(rows[4].base, "develop");
    assert_eq!((rows[4].additions, rows[4].files), (Some(5), Some(5)));
    for r in &rows[5..] {
        assert_eq!((r.base.as_str(), r.additions, r.deletions, r.files, r.checks.as_deref()), ("main", None, None, None, None), "{}", r.identifier);
        assert_eq!(r.number, Some(pulls_number(&r.url)));
    }
    assert_eq!((rows[5].state.as_str(), rows[6].state.as_str()), ("open", "merged"), "the state the card has");
}

fn pulls_number(url: &str) -> u64 {
    url.rsplit('/').next().unwrap().parse().unwrap()
}

#[tokio::test]
async fn a_bitbucket_pull_request_and_one_gh_cant_say_show_what_hersir_knows() {
    let h = Hub::new();
    let gh = h.project("SHOP", "https://github.com/acme/shop");
    let bb = h.project("BB", "https://bitbucket.org/acme/shop-bb");
    let (bb_id, bb_card) = h.card(&bb, "On Bitbucket", "hersir/bb", Some(("https://bitbucket.org/acme/shop-bb/pull-requests/7", "open")));
    let (_, gone) = h.card(&gh, "gh can't say", "hersir/gone", Some((&format!("{PR}99"), "draft")));
    h.qa(&bb_id, "qa_pass", 1);
    h.qa(&bb_id, "qa_fail", 2);

    let rows = h.rows(&[&bb_card, &gone]).await;
    assert_eq!(rows.len(), 2);
    assert_eq!((rows[0].number, rows[0].base.as_str(), rows[0].state.as_str(), rows[0].additions, rows[0].files), (Some(7), "main", "open", None, None));
    assert_eq!(rows[0].qa.as_deref(), Some("failed"), "QA's latest verdict");
    assert_eq!((rows[1].state.as_str(), rows[1].base.as_str(), rows[1].additions, rows[1].checks.as_deref()), ("draft", "main", None, None));
    assert_eq!(h.calls(), vec![format!("pr view 99 --repo acme/shop --json {SUMMARY}")], "gh isn't asked about Bitbucket");
}

#[tokio::test]
async fn the_window_and_a_device_ask_for_the_rows_by_the_command_pull_requests_for_with_card_ids() {
    // the window's api.ts sends it, and the allowlist reads it, by these names
    let api = include_str!("../../../src/api.ts");
    assert!(api.contains(r#"invoke<T.PullRow[]>("pull_requests_for", { cardIds })"#));
    let dispatch = include_str!("../../src/remote/dispatch.rs");
    assert!(dispatch.contains("read pull_requests_for = commands::pull_requests_for [st] (card_ids: Vec<String>);"));
}
