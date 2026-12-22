//! HT-70 QA: what waits for you links to its cards and their pull requests (`waiting::waiting`'s `links`).
//! - Every kind on Hersir's own data: a hold, run_for_me and review entry links its card (HT-93: a card in Deploy has none); a question or an approval
//!   the cards it names, in its order (the Chief's and a Coordinator's); a question about no card and a call that waits
//!   for Approve have none. `card` and `pullRequest` stay as they were. As JSON word for word: `{card, pullRequest}`.
//! - A card with an open pull request carries it on its link (GitHub's with the lines gh says, Bitbucket's with its link
//!   and provider), one without none, one that is merged or closed none. A link has a card's title as it is now.
//! - A card to review: its `pullRequest` gets `url` and `provider` too.
//! - A permission entry links the card of the agent run that asks; the Chief's own question about a tool links none.
//! - `link_pull`: only an open or draft pull request with a number; lines and files not known are 0.
//! "GitHub" is a fake gh (`pr view <n>` answers from a file) and Bitbucket has no login here, so nothing reaches either.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use gizai_core::model::*;
use gizai_core::{chat, coordinator, pending, projects, runs, settings, tasks, team, workflow};
use gizai_lib::AppState;
use gizai_lib::waiting::{self, Waiting};
use serde_json::{Value, json};

/// Hersir with the Chief (Team Lead, Chat on) and its main chat; nothing starts on a card that moves.
struct Board {
    st: AppState,
    lead: String,
    main: String,
    columns: HashMap<String, String>,
    tmp: PathBuf,
}

fn board(dir: &Path) -> Board {
    let st = gizai_lib::test_state(dir);
    settings::set(&st.db, "agents_paused", &true).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let columns = team::get(&st.db, &team_id).unwrap().states.into_iter().map(|s| (s.category, s.id)).collect();
    let lead = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    let (main, _) = chat::main_thread(&st.db, &st.you_id, &lead).unwrap();
    Board { st, lead, main, columns, tmp: dir.to_path_buf() }
}

impl Board {
    /// A project without a repository: none of its cards can have a pull request.
    fn project(&self, name: &str, key: &str) -> String {
        projects::create(&self.st.db, &self.st.you_id, ProjectInput { name: name.into(), key: key.into(), ..Default::default() }).unwrap()
    }
    /// A project with its local clone at tmp/<key> and its repository at `url` (GitHub or Bitbucket).
    fn project_at(&self, name: &str, key: &str, url: &str) -> String {
        let local = self.tmp.join(format!("local-{key}"));
        std::fs::create_dir_all(&local).unwrap();
        projects::create(&self.st.db, &self.st.you_id, ProjectInput { name: name.into(), key: key.into(), repo_path: Some(local.to_string_lossy().into()),
            repo_url: Some(url.into()), default_branch: Some("main".into()), ..Default::default() }).unwrap()
    }
    fn card(&self, project: &str, title: &str, category: Option<&str>, yours: bool) -> String {
        let id = tasks::create(&self.st.db, &self.st.you_id, TaskInput { project_id: project.into(), title: title.into(),
            state_id: category.map(|c| self.columns[c].clone()), assignee_id: yours.then(|| self.st.you_id.clone()), ..Default::default() }).unwrap();
        // a branch, as an agent's first run makes one: a pull request is followed only on a card with a branch
        self.st.db.write(None, |w| { w.conn().execute("UPDATE tasks SET branch=?2 WHERE id=?1", [id.as_str(), &format!("hersir/{id}")])?; Ok(()) }).unwrap();
        id
    }
    /// The card's pull request as the PR check saved it: its link and state (open, draft, merged or closed).
    fn pull(&self, card: &str, url: &str, state: &str) {
        gizai_core::pulls::record(&self.st.db, None, card, url, state, false).unwrap();
    }
    fn identifier(&self, card: &str) -> String {
        tasks::get(&self.st.db, card).unwrap().identifier
    }
    fn hold(&self, card: &str, why: &str) {
        tasks::update(&self.st.db, &self.st.you_id, card, TaskPatch { hold: Some("blocked".into()), hold_reason: Some(why.into()), ..Default::default() }).unwrap();
    }
    /// `by` asks about `cards` in `thread`: the item's id.
    fn ask_in(&self, by: &str, thread: &str, kind: &str, title: &str, cards: &[&str], body: &str) -> String {
        chat::add_item(&self.st.db, by, thread, &chat::NewItem { title: title.into(), kind: kind.into(), task_ids: cards.iter().map(|c| c.to_string()).collect(),
            body_md: body.into(), answers: vec![], run_id: None, recommended: None, questions: vec![] }).unwrap().item.id
    }
    /// The Chief asks about `cards` in the main chat.
    fn ask(&self, kind: &str, title: &str, cards: &[&str], body: &str) -> String {
        self.ask_in(&self.lead, &self.main, kind, title, cards, body)
    }
    fn call(&self) -> String {
        pending::keep(&self.st.db, pending::NewPending { thread_id: self.main.clone(), run_id: None, actor_id: self.lead.clone(), tool: "web_fetch".into(),
            args: json!({"url": "https://example.com"}), outside_tool: "mcp__chrome-devtools__new_page".into(), note_key: None }).unwrap().id
    }
    /// The card's backend run ends with needs_decision and asks you to run `commands` (Run this for me).
    fn run_for_me(&self, card: &str, commands: &[&str]) {
        let team_id = team::list(&self.st.db).unwrap()[0].id.clone();
        let agent = team::add_agent(&self.st.db, &self.st.you_id, &team_id, AgentInput { name: format!("Backend {card}"), role_key: "backend".into(),
            ..Default::default() }).unwrap();
        tasks::move_to(&self.st.db, &self.st.you_id, card, &self.columns["ready"], "a1").unwrap();
        let at = self.tmp.join("run");
        let at = at.to_string_lossy();
        let r = runs::create(&self.st.db, &agent, card, "backend", "S", &at, &at, &format!("hersir/{card}"), &format!("{at}/r.jsonl")).unwrap();
        workflow::move_on_start(&self.st.db, &agent, card).unwrap();
        workflow::apply_outcome_with(&self.st.db, &r, Some(&Outcome { outcome: "needs_decision".into(), summary: "Run it for me.".into(), issues: vec![] }),
            &commands.iter().map(|c| c.to_string()).collect::<Vec<_>>()).unwrap();
    }
}

async fn list(st: &AppState) -> Vec<Waiting> {
    waiting::waiting(st).await.unwrap()
}

/// The entry `id` of `got`, as JSON.
fn entry(got: &[Waiting], id: &str) -> Value {
    serde_json::to_value(got.iter().find(|w| w.id == id).unwrap_or_else(|| panic!("no entry {id}: {:?}", got.iter().map(|w| &w.id).collect::<Vec<_>>())))
        .unwrap()
}

/// A link without a pull request, as JSON.
fn bare(id: &str, title: &str) -> Value {
    json!({"card": {"id": id, "title": title}, "pullRequest": null})
}

#[tokio::test]
async fn every_kind_links_its_cards_word_for_word_and_a_card_without_a_pull_request_has_none() {
    let tmp = tempfile::tempdir().unwrap();
    let b = board(tmp.path());
    let (web, api, bill, docs) = (b.project("website", "SITE"), b.project("shop-api", "API"), b.project("billing", "BILL"), b.project("docs", "DOCS"));

    let footer = b.card(&web, "Tidy the footer links", None, false);
    let header = b.card(&web, "The header shows no logo", None, false);
    // a question about two cards names them in its order: the second first
    let question = b.ask("question", "Ship both?", &[&header, &footer], "Ship both today?");
    let orders = b.card(&api, "Orders endpoint", None, false);
    let approval = b.ask("approval", "Add a column?", &[&orders], "Can I add a column to orders?");
    let nothing = b.ask("question", "Quiet hours?", &[], "Should agents run at night?");
    let call = b.call();
    let bank = b.card(&bill, "Pay out", None, false);
    b.hold(&bank, "Which bank?");
    let libpq = b.card(&api, "Postgres driver", None, false);
    b.run_for_me(&libpq, &["sudo apt install libpq-dev"]);
    let review = b.card(&docs, "New install guide", Some("review"), true);
    let deploy = b.card(&docs, "Release notes", Some("deploy"), true);

    let got = list(&b.st).await;
    assert_eq!(got.len(), 7, "HT-93: not the card in Deploy: {:?}", got.iter().map(|w| &w.id).collect::<Vec<_>>());
    let links = |id: &str| entry(&got, id)["links"].clone();
    assert_eq!(links(&question), json!([bare("SITE-2", "The header shows no logo"), bare("SITE-1", "Tidy the footer links")]),
        "a question about two cards: both, in its order, each without a pull request");
    assert_eq!(links(&approval), json!([bare(&b.identifier(&orders), "Orders endpoint")]), "an approval: the card it names");
    assert_eq!(links(&nothing), json!([]), "a question about no card: none");
    assert_eq!(links(&format!("call:{call}")), json!([]), "a call that waits for Approve: none");
    assert_eq!(links(&format!("hold:{bank}")), json!([bare("BILL-1", "Pay out")]), "a hold: its card");
    assert_eq!(links(&format!("run_for_me:{libpq}")), json!([bare(&b.identifier(&libpq), "Postgres driver")]), "run for me: its card");
    assert_eq!(links(&format!("review:{review}")), json!([bare(&b.identifier(&review), "New install guide")]), "a review: its card");
    assert!(!got.iter().any(|w| w.id == format!("deploy:{deploy}") || w.kind == "deploy"), "HT-93: a card in Deploy has no entry");

    // `card` stays as it was: an item's first card, a card entry's own card
    assert_eq!(entry(&got, &question)["card"], json!({"id": "SITE-2", "title": "The header shows no logo"}));
    assert_eq!(entry(&got, &format!("hold:{bank}"))["card"], json!({"id": "BILL-1", "title": "Pay out"}));
    assert!(got.iter().all(|w| w.pull_request.is_none()), "no pull request anywhere");
    // the same links from entries(), before any pull request is looked up
    let plain = waiting::entries(&b.st, true).unwrap();
    for w in &got {
        let e = plain.iter().find(|p| p.id == w.id).unwrap();
        assert_eq!(e.links, w.links, "{}", w.id);
    }
}

#[tokio::test]
async fn a_coordinators_question_links_the_cards_it_names_with_their_titles_as_they_are_now() {
    let tmp = tempfile::tempdir().unwrap();
    let b = board(tmp.path());
    let ht = b.project("Hersir trimmed", "HT");
    coordinator::ensure(&b.st.db, &b.st.you_id, &ht).unwrap();
    let actor = coordinator::of(&b.st.db, &ht).unwrap().expect("HT's Coordinator").actor_id;
    let thread = coordinator::thread(&b.st.db, &b.st.you_id, &ht).unwrap();
    let (one, two) = (b.card(&ht, "Export as CSV", None, false), b.card(&ht, "Import from CSV", None, false));
    let asked = b.ask_in(&actor, &thread, "question", "Which format?", &[&one, &two], "CSV or JSON?");
    let got = list(&b.st).await;
    assert_eq!(entry(&got, &asked)["links"], json!([bare("HT-1", "Export as CSV"), bare("HT-2", "Import from CSV")]), "a Coordinator's question");
    assert_eq!(entry(&got, &asked)["project"]["name"], json!("Hersir trimmed"));

    // a card renamed since: its link has the title it has now
    tasks::update(&b.st.db, &b.st.you_id, &two, TaskPatch { title: Some("Import from CSV and JSON".into()), ..Default::default() }).unwrap();
    let got = list(&b.st).await;
    assert_eq!(entry(&got, &asked)["links"], json!([bare("HT-1", "Export as CSV"), bare("HT-2", "Import from CSV and JSON")]));
}

#[test]
fn a_permission_entry_links_the_card_of_the_run_that_asks_and_the_chiefs_own_question_none() {
    let tmp = tempfile::tempdir().unwrap();
    let b = board(tmp.path());
    let web = b.project("website", "WEB");
    let card = tasks::get(&b.st.db, &b.card(&web, "Hero image", None, false)).unwrap();
    let ask = gizai_lib::runs::Ask { request_id: "toolu_01".into(), tool: "Bash".into(), input: json!({"command": "npm test"}), suggestions: vec![], since: 7 };
    let open = gizai_lib::runs::OpenAsk { run_id: "run-1".into(), task_id: card.id.clone(), agent_name: "Backend Agent".into(), ask };
    let w = waiting::permission_entry(&open, Some(&card));
    assert_eq!(serde_json::to_value(&w).unwrap()["links"], json!([bare("WEB-1", "Hero image")]), "the card of the agent run");
    assert_eq!(serde_json::to_value(&w).unwrap()["card"], json!({"id": "WEB-1", "title": "Hero image"}), "card stays");
    assert_eq!(waiting::permission_entry(&open, None).links, vec![], "a run without its card: none");

    let chiefs = gizai_lib::asks::OpenAsk { run_id: "run-2".into(), thread_id: b.main.clone(), project: None,
        ask: gizai_lib::asks::Ask { request_id: "req-1".into(), tool: "Bash".into(), input: json!({"command": "ls"}), suggestions: vec![], since: 8 } };
    let w = waiting::ask_entry(&chiefs);
    assert_eq!(serde_json::to_value(&w).unwrap()["links"], json!([]), "the Chief's own question about a tool: none");
}

#[test]
fn link_pull_takes_only_an_open_or_draft_pull_request_with_a_number() {
    let row = gizai_lib::pulls::PullRow {
        task_id: "t1".into(), identifier: "HT-55".into(), title: "The Chief chat shows no reply".into(), url: "https://github.com/acme/hersir/pull/316".into(),
        number: Some(316), provider: "github".into(), branch: "hersir/ht-55".into(), base: "main".into(), state: "open".into(), checks: None,
        conflicts: None, qa: Some("passed".into()), additions: Some(12), deletions: Some(3), files: Some(2),
    };
    let p = waiting::link_pull(&row).expect("an open one");
    assert_eq!(serde_json::to_value(&p).unwrap(), json!({"number": 316, "title": "The Chief chat shows no reply", "added": 12, "removed": 3, "files": 2,
        "qa": "passed", "url": "https://github.com/acme/hersir/pull/316", "provider": "github"}), "camelCase, as types.ts");
    // a draft on Bitbucket whose lines and files Bitbucket didn't say: 0
    let draft = gizai_lib::pulls::PullRow { state: "draft".into(), provider: "bitbucket".into(), url: "https://bitbucket.org/acme/hersir/pull-requests/7".into(),
        number: Some(7), additions: None, deletions: None, files: None, qa: None, ..row.clone() };
    assert_eq!(serde_json::to_value(waiting::link_pull(&draft).unwrap()).unwrap(), json!({"number": 7, "title": "The Chief chat shows no reply",
        "added": 0, "removed": 0, "files": 0, "url": "https://bitbucket.org/acme/hersir/pull-requests/7", "provider": "bitbucket"}));
    for state in ["merged", "closed"] {
        assert_eq!(waiting::link_pull(&gizai_lib::pulls::PullRow { state: state.into(), ..row.clone() }), None, "{state}");
    }
    assert_eq!(waiting::link_pull(&gizai_lib::pulls::PullRow { number: None, ..row.clone() }), None, "without a number");
}

// ---- GitHub and Bitbucket (a fake gh; Bitbucket without a login) ----

/// Writes an executable script through a child `sh`, so this process never holds it open for writing (ETXTBSY).
#[cfg(unix)]
fn write_script(path: &Path, script: &str) {
    use std::io::Write;
    let mut sh = Command::new("sh").args(["-c", r#"cat > "$1" && chmod 755 "$1""#, "sh"]).arg(path)
        .stdin(std::process::Stdio::piped()).spawn().unwrap();
    sh.stdin.take().unwrap().write_all(script.as_bytes()).unwrap();
    assert!(sh.wait().unwrap().success(), "can't write {}", path.display());
}

/// A fake gh (as HT-12's): `pr view <n>` answers with dir/view-<n>.json, and fails like gh without it.
#[cfg(unix)]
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

#[cfg(unix)]
fn view(gh: &Path, number: u64, branch: &str, added: u64, removed: u64, files: u64) {
    std::fs::write(gh.join(format!("view-{number}.json")), json!({"number": number, "url": format!("https://github.com/acme/shop/pull/{number}"),
        "state": "OPEN", "isDraft": false, "headRefName": branch, "baseRefName": "main", "additions": added, "deletions": removed, "changedFiles": files,
        "statusCheckRollup": []}).to_string()).unwrap();
}

// Linux and macOS only: the fake gh is a shell script, which Windows can't start.
#[cfg(unix)]
#[tokio::test]
async fn each_card_carries_its_open_pull_request_on_github_or_bitbucket_and_one_without_only_its_card() {
    let tmp = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let b = board(tmp.path());
    let gh = tmp.path().join("gh");
    settings::set(&b.st.db, "gh_bin", &fake_gh(&gh).to_string_lossy().to_string()).unwrap();
    let api = b.project_at("shop-api", "API", "https://github.com/acme/shop");
    let bill = b.project_at("billing", "BILL", "https://bitbucket.org/acme/billing");

    // API-1 on hold with GitHub's #212 (gh says its lines); API-2 without a pull request; API-3 whose #214 is merged
    let held = b.card(&api, "Orders endpoint", None, false);
    b.pull(&held, "https://github.com/acme/shop/pull/212", "open");
    b.hold(&held, "Which currency?");
    view(&gh, 212, &format!("hersir/{held}"), 182, 40, 6);
    let bare_card = b.card(&api, "Refunds", None, false);
    let merged = b.card(&api, "Invoices", None, false);
    b.pull(&merged, "https://github.com/acme/shop/pull/214", "merged");
    // BILL-1 asks you to run a command and has Bitbucket's #7 open (no login here: Bitbucket isn't asked, so no lines)
    let bank = b.card(&bill, "Pay out", None, false);
    b.run_for_me(&bank, &["make db"]);
    b.pull(&bank, "https://bitbucket.org/acme/billing/pull-requests/7", "open");
    // BILL-2 has a draft
    let draft = b.card(&bill, "Statements", None, false);
    b.pull(&draft, "https://bitbucket.org/acme/billing/pull-requests/8", "draft");
    // a question about two cards (one with a pull request, one without), and one about the others
    let two = b.ask("question", "Ship both?", &[&held, &bare_card], "Ship both today?");
    let others = b.ask("approval", "Close them?", &[&merged, &bank, &draft], "Close these?");

    let got = list(&b.st).await;
    let github_212 = json!({"number": 212, "title": "Orders endpoint", "added": 182, "removed": 40, "files": 6,
        "url": "https://github.com/acme/shop/pull/212", "provider": "github"});
    let bitbucket_7 = json!({"number": 7, "title": "Pay out", "added": 0, "removed": 0, "files": 0,
        "url": "https://bitbucket.org/acme/billing/pull-requests/7", "provider": "bitbucket"});
    let bitbucket_8 = json!({"number": 8, "title": "Statements", "added": 0, "removed": 0, "files": 0,
        "url": "https://bitbucket.org/acme/billing/pull-requests/8", "provider": "bitbucket"});
    let api1 = json!({"id": "API-1", "title": "Orders endpoint"});
    assert_eq!(entry(&got, &format!("hold:{held}"))["links"], json!([{"card": api1, "pullRequest": github_212}]),
        "a held card: its chip and its pull request on GitHub, with the lines gh said");
    assert_eq!(entry(&got, &format!("run_for_me:{bank}"))["links"], json!([{"card": {"id": "BILL-1", "title": "Pay out"}, "pullRequest": bitbucket_7}]),
        "run for me: its pull request on Bitbucket");
    assert_eq!(entry(&got, &two)["links"], json!([{"card": api1, "pullRequest": github_212}, bare("API-2", "Refunds")]),
        "a question about two cards: the one without a pull request has only its card");
    assert_eq!(entry(&got, &others)["links"], json!([bare("API-3", "Invoices"), {"card": {"id": "BILL-1", "title": "Pay out"}, "pullRequest": bitbucket_7},
        {"card": {"id": "BILL-2", "title": "Statements"}, "pullRequest": bitbucket_8}]), "a merged one has none; a draft is still open");
    // gh was asked about #212 once, though two entries link it
    let asked = std::fs::read_to_string(gh.join("gh-args")).unwrap_or_default();
    assert_eq!(asked.lines().filter(|l| l.starts_with("pr view 212")).count(), 1, "{asked}");
    // the same again: gh's answer is kept, nothing changes
    assert_eq!(serde_json::to_value(list(&b.st).await).unwrap(), serde_json::to_value(&got).unwrap());
    assert_eq!(std::fs::read_to_string(gh.join("gh-args")).unwrap().lines().filter(|l| l.starts_with("pr view 212")).count(), 1);
}

#[cfg(unix)]
#[tokio::test]
async fn a_card_to_review_has_its_pull_request_with_its_link_and_provider_and_the_same_on_its_link() {
    let tmp = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let b = board(tmp.path());
    let gh = tmp.path().join("gh");
    settings::set(&b.st.db, "gh_bin", &fake_gh(&gh).to_string_lossy().to_string()).unwrap();
    let api = b.project_at("shop-api", "API", "https://github.com/acme/shop");
    let review = b.card(&api, "Refunds", Some("review"), true);
    b.pull(&review, "https://github.com/acme/shop/pull/316", "open");
    view(&gh, 316, &format!("hersir/{review}"), 9, 1, 2);
    let got = list(&b.st).await;
    let e = entry(&got, &format!("review:{review}"));
    let pr = json!({"number": 316, "title": "Refunds", "added": 9, "removed": 1, "files": 2, "url": "https://github.com/acme/shop/pull/316", "provider": "github"});
    assert_eq!(e["pullRequest"], pr, "url and provider, from HT-83's PullRow");
    assert_eq!(e["links"], json!([{"card": {"id": "API-1", "title": "Refunds"}, "pullRequest": pr}]));
}
