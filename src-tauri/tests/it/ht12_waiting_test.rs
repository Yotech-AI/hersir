//! HT-12 QA: everything that waits for you (`waiting.rs`), the blocks under "Waiting for you" at the end of the main chat.
//! - Nothing waits: an empty list, so the window shows no section and no count.
//! - On Hersir's own data, each kind it makes today: what the Chief asks (question, approval, and one about no card), a
//!   call that waits for Approve, a card on hold, a card whose agent asks you to run a command, a card to review and one to
//!   deploy, the oldest first, each with the id, head line, card and text the card's contract names, as JSON word for word.
//!   `permission` is HT-17's and HT-19's: nothing makes one yet.
//! - A card to review carries its pull request (number, lines, files) and QA's verdict when GitHub can say (a fake gh).
//! - The status bar counts the entries of `waiting()` per project: an item of the Chief's in its first card's project only,
//!   a call that waits for Approve in none.
//! - `waiting_done` writes the note line in the main chat ("You merged API-41"); something else is refused; without a main
//!   chat nothing is written.
//! - A device calls both as the window does (`dispatch::handler` over Tauri's mock app).
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use gizai_core::model::*;
use gizai_core::{chat, pending, projects, runs, settings, tasks, team, workflow};
use gizai_lib::AppState;
use gizai_lib::remote::{Caller, dispatch};
use gizai_lib::status_bar::status_bar;
use gizai_lib::waiting::{self, Waiting};
use serde_json::{Value, json};

/// Hersir with the Chief (Team Lead, Chat on) and its main chat; nothing starts on a card that moves.
struct Board {
    st: AppState,
    lead: String,
    main: String,
    /// The team's columns: category → id.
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
    fn project(&self, name: &str, key: &str) -> String {
        projects::create(&self.st.db, &self.st.you_id, ProjectInput { name: name.into(), key: key.into(), ..Default::default() }).unwrap()
    }
    /// A card of `project` in the column of `category` (None: the board's first), and assigned to you when `yours`.
    fn card(&self, project: &str, title: &str, category: Option<&str>, yours: bool) -> String {
        tasks::create(&self.st.db, &self.st.you_id, TaskInput { project_id: project.into(), title: title.into(),
            state_id: category.map(|c| self.columns[c].clone()), assignee_id: yours.then(|| self.st.you_id.clone()), ..Default::default() }).unwrap()
    }
    /// HT-83: a card of `project` in the column of `category`, assigned to another person (Anna): it is hers, not yours.
    fn annas(&self, project: &str, title: &str, category: &str) -> String {
        let anna = gizai_core::users::create(&self.st.db, &self.st.you_id, "Anna", None).unwrap();
        tasks::create(&self.st.db, &self.st.you_id, TaskInput { project_id: project.into(), title: title.into(),
            state_id: Some(self.columns[category].clone()), assignee_id: Some(anna), ..Default::default() }).unwrap()
    }
    fn identifier(&self, card: &str) -> String {
        tasks::get(&self.st.db, card).unwrap().identifier
    }
    fn hold(&self, card: &str, why: &str) {
        tasks::update(&self.st.db, &self.st.you_id, card, TaskPatch { hold: Some("blocked".into()), hold_reason: Some(why.into()), ..Default::default() }).unwrap();
    }
    /// The Chief asks about `cards` in the main chat: the item's id.
    fn ask(&self, kind: &str, title: &str, cards: &[&str], body: &str, answers: &[&str]) -> String {
        chat::add_item(&self.st.db, &self.lead, &self.main, &chat::NewItem { title: title.into(), kind: kind.into(), task_ids: cards.iter().map(|c| c.to_string()).collect(),
            body_md: body.into(), answers: answers.iter().map(|a| a.to_string()).collect(), run_id: None, recommended: None }).unwrap().item.id
    }
    /// A call of the Chief's in the main chat that waits for Approve: its pending action's id.
    fn call(&self) -> String {
        pending::keep(&self.st.db, pending::NewPending { thread_id: self.main.clone(), run_id: None, actor_id: self.lead.clone(), tool: "web_fetch".into(),
            args: json!({"url": "https://example.com"}), outside_tool: "mcp__chrome-devtools__new_page".into(), note_key: None }).unwrap().id
    }
    /// The card's backend run ends with needs_decision and asks you to run `commands` (Run this for me, GA-31).
    fn run_for_me(&self, card: &str, why: &str, commands: &[&str]) {
        let team_id = team::list(&self.st.db).unwrap()[0].id.clone();
        let agent = team::add_agent(&self.st.db, &self.st.you_id, &team_id, AgentInput { name: format!("Backend {card}"), role_key: "backend".into(),
            ..Default::default() }).unwrap();
        tasks::move_to(&self.st.db, &self.st.you_id, card, &self.columns["ready"], "a1").unwrap();
        let at = self.tmp.join("run");
        let at = at.to_string_lossy();
        let r = runs::create(&self.st.db, &agent, card, "backend", "S", &at, &at, "gizai/x", &format!("{at}/r.jsonl")).unwrap();
        workflow::move_on_start(&self.st.db, &agent, card).unwrap();
        workflow::apply_outcome_with(&self.st.db, &r, Some(&Outcome { outcome: "needs_decision".into(), summary: why.into(), issues: vec![] }),
            &commands.iter().map(|c| c.to_string()).collect::<Vec<_>>()).unwrap();
    }
    /// Sets one time by SQL, so the order is the test's.
    fn at(&self, sql: &str, id: &str, at: i64) {
        self.st.db.write(None, |w| { w.conn().execute(sql, rusqlite::params![id, at])?; Ok(()) }).unwrap();
    }
    fn notes(&self) -> Vec<(String, Value)> {
        chat::messages(&self.st.db, &self.main).unwrap().into_iter().filter(|m| m.role == "system")
            .map(|m| (m.body_md.unwrap_or_default(), m.meta.unwrap_or(Value::Null))).collect()
    }
}

async fn list(st: &AppState) -> Vec<Waiting> {
    waiting::waiting(st).await.unwrap()
}

#[tokio::test]
async fn nothing_waits_gives_an_empty_list() {
    let tmp = tempfile::tempdir().unwrap();
    let b = board(tmp.path());
    let p = b.project("website", "WEB");
    // a card in To do, one in Review that is another person's (HT-83), and an item that was answered: none waits for you
    b.card(&p, "Footer", Some("ready"), false);
    b.annas(&p, "Header", "review");
    let site = b.card(&p, "Links", None, false);
    let item = b.ask("question", "Delete them?", &[&site], "Delete the old pages?", &["Yes"]);
    chat::dismiss_item(&b.st.db, &b.st.you_id, &item).unwrap();
    assert_eq!(list(&b.st).await, vec![]);
    assert_eq!(serde_json::to_value(list(&b.st).await).unwrap(), json!([]));
    assert!(status_bar(&b.st).unwrap().iter().all(|s| s.waiting == 0), "and the status bar counts nothing");
}

/// One of each kind Hersir makes today, made in another order than the oldest first, with its times set.
#[tokio::test]
async fn every_kind_from_hersirs_own_data_the_oldest_first_as_the_contract_says() {
    let tmp = tempfile::tempdir().unwrap();
    let b = board(tmp.path());
    let (web, api, bill, docs) = (b.project("website", "SITE"), b.project("shop-api", "API"), b.project("billing", "BILL"), b.project("docs", "DOCS"));

    let footer = b.card(&web, "Tidy the footer links", None, false);
    let question = b.ask("question", "Delete the pages?", &[&footer], "The footer links to three pages that are gone. Delete them, or keep them?",
        &["Delete the pages", "Keep them, take the links out"]);
    let orders = b.card(&api, "Orders endpoint", None, false);
    let approval = b.ask("approval", "Add a column?", &[&orders], "Can I add a column to orders?", &[]);
    let nothing = b.ask("question", "Quiet hours?", &[], "Should agents run at night?", &["Yes", "No", "Only QA"]);
    let call = b.call();
    let bank = b.card(&bill, "Pay out", None, false);
    b.hold(&bank, "Which bank?");
    let libpq = b.card(&api, "Postgres driver", None, false);
    b.run_for_me(&libpq, "libpq is missing.", &["sudo apt install libpq-dev"]);
    let review = b.card(&docs, "New install guide", Some("review"), true);
    let deploy = b.card(&docs, "Release notes", Some("deploy"), true);

    // the oldest first: review 1, question 2, hold 3, call 4, run_for_me 5, approval 6, deploy 7, the item about no card 8
    b.at("UPDATE tasks SET updated_at=?2 WHERE id=?1", &review, 1_000);
    b.at("UPDATE chat_messages SET created_at=?2 WHERE id=?1", &question, 2_000);
    b.at("UPDATE tasks SET hold_at=?2 WHERE id=?1", &bank, 3_000);
    b.at("UPDATE pending_actions SET created_at=?2 WHERE id=?1", &call, 4_000);
    b.at("UPDATE tasks SET hold_at=?2 WHERE id=?1", &libpq, 5_000);
    b.at("UPDATE chat_messages SET created_at=?2 WHERE id=?1", &approval, 6_000);
    b.at("UPDATE tasks SET updated_at=?2 WHERE id=?1", &deploy, 7_000);
    b.at("UPDATE chat_messages SET created_at=?2 WHERE id=?1", &nothing, 8_000);

    let got = list(&b.st).await;
    let kinds: Vec<(&str, &str)> = got.iter().map(|w| (w.kind.as_str(), w.title.as_str())).collect();
    assert_eq!(kinds, [("review", "docs is ready for your review"), ("question", "website asks"), ("hold", "billing has a card on hold"),
        ("approval", "The Chief waits for your OK"), ("run_for_me", "shop-api asks you to run a command"), ("approval", "shop-api asks for your OK"),
        ("deploy", "docs is ready to deploy"), ("question", "The Chief asks")], "every kind, the oldest first");
    assert!(got.iter().all(|w| w.kind != "permission"), "permission is HT-17's and HT-19's");

    let v = serde_json::to_value(&got).unwrap();
    let named = |id: &str, name: &str| json!({"id": id, "name": name});
    // HT-70: each entry links the cards it is about, each with its open pull request (none here: no repository)
    let links = |cards: &[(&str, &str)]| json!(cards.iter().map(|(id, title)| json!({"card": {"id": id, "title": title}, "pullRequest": null})).collect::<Vec<_>>());
    assert_eq!(v[0], json!({"id": format!("review:{review}"), "kind": "review", "project": named(&docs, "docs"),
        "card": {"id": b.identifier(&review), "title": "New install guide"}, "title": "docs is ready for your review", "since": 1_000,
        "links": links(&[(&b.identifier(&review), "New install guide")])}),
        "a card to review: no pull request without GitHub, and nothing it doesn't have");
    assert_eq!(v[1], json!({"id": question, "kind": "question", "project": named(&web, "website"), "card": {"id": "SITE-1", "title": "Tidy the footer links"},
        "title": "website asks", "text": "The footer links to three pages that are gone. Delete them, or keep them?",
        "answers": ["Delete the pages", "Keep them, take the links out"], "since": 2_000, "links": links(&[("SITE-1", "Tidy the footer links")]),
        // HT-81: an ask's entry says which ready answer is recommended, null when none
        "recommended": null}), "the question in full, with its ready answers");
    assert_eq!(v[2], json!({"id": format!("hold:{bank}"), "kind": "hold", "project": named(&bill, "billing"), "card": {"id": "BILL-1", "title": "Pay out"},
        "title": "billing has a card on hold", "text": "Which bank?", "since": 3_000, "links": links(&[("BILL-1", "Pay out")])}), "why the card is on hold");
    assert_eq!(v[3], json!({"id": format!("call:{call}"), "kind": "approval", "title": "The Chief waits for your OK", "text": "Call web_fetch", "since": 4_000,
        "links": []}),
        "a call that waits: of no project or card, its preview line");
    assert_eq!(v[4], json!({"id": format!("run_for_me:{libpq}"), "kind": "run_for_me", "project": named(&api, "shop-api"),
        "card": {"id": b.identifier(&libpq), "title": "Postgres driver"}, "title": "shop-api asks you to run a command", "text": "libpq is missing.",
        "commands": ["sudo apt install libpq-dev"], "since": 5_000, "links": links(&[(&b.identifier(&libpq), "Postgres driver")])}),
        "the command, exactly as the agent wrote it");
    assert_eq!(v[5], json!({"id": approval, "kind": "approval", "project": named(&api, "shop-api"), "card": {"id": b.identifier(&orders), "title": "Orders endpoint"},
        "title": "shop-api asks for your OK", "text": "Can I add a column to orders?", "since": 6_000, "links": links(&[(&b.identifier(&orders), "Orders endpoint")]),
        "recommended": null}),
        "an approval without ready answers has none");
    assert_eq!(v[6], json!({"id": format!("deploy:{deploy}"), "kind": "deploy", "project": named(&docs, "docs"),
        "card": {"id": b.identifier(&deploy), "title": "Release notes"}, "title": "docs is ready to deploy", "since": 7_000,
        "links": links(&[(&b.identifier(&deploy), "Release notes")])}));
    assert_eq!(v[7], json!({"id": nothing, "kind": "question", "title": "The Chief asks", "text": "Should agents run at night?",
        "answers": ["Yes", "No", "Only QA"], "since": 8_000, "links": [], "recommended": null}), "about no card: no project or card, at most three ready answers");

    // a card in Review that is another person's (HT-83), or one that is done, doesn't wait for you
    b.annas(&docs, "Someone else's", "review");
    b.card(&docs, "Shipped", Some("done"), true);
    assert_eq!(list(&b.st).await.len(), 8);

    // dealt with, each leaves: an answer, ×, Approve or Discard, Clear hold, a move on
    chat::dismiss_item(&b.st.db, &b.st.you_id, &question).unwrap();
    tasks::update(&b.st.db, &b.st.you_id, &bank, TaskPatch { hold: Some(String::new()), ..Default::default() }).unwrap();
    tasks::move_to(&b.st.db, &b.st.you_id, &review, &b.columns["done"], "z9").unwrap();
    let left: Vec<String> = list(&b.st).await.into_iter().map(|w| w.id).collect();
    assert_eq!(left, [format!("call:{call}"), format!("run_for_me:{libpq}"), approval.clone(), format!("deploy:{deploy}"), nothing.clone()]);
}

#[tokio::test]
async fn the_status_bar_counts_the_entries_of_waiting_per_project() {
    let tmp = tempfile::tempdir().unwrap();
    let b = board(tmp.path());
    let (web, api, blog) = (b.project("website", "SITE"), b.project("shop-api", "API"), b.project("blog", "BLOG"));
    let (home, orders) = (b.card(&web, "Home", None, false), b.card(&api, "Orders", None, false));
    // an item about cards of two projects: in the project of its first card only (it is one block)
    b.ask("question", "Ship both?", &[&home, &orders], "Ship both today?", &[]);
    // a call that waits for Approve: of no project
    b.call();
    let held = b.card(&api, "Refunds", None, false);
    b.hold(&held, "Which provider?");
    b.card(&api, "Invoices", Some("review"), true);
    b.card(&api, "Payouts", Some("deploy"), true);

    let entries = waiting::entries(&b.st, true).unwrap();
    assert_eq!(entries.len(), 5, "the item, the call, the hold, the review and the deploy");
    let per = waiting::per_project(&entries);
    let (w, a) = (&per[&web], &per[&api]);
    assert_eq!((w.asks, w.held, w.review), (1, 0, 0));
    assert_eq!((a.asks, a.held, a.review), (0, 1, 2), "a card to deploy counts with those to review");
    assert!(!per.contains_key(&blog));
    assert_eq!(waiting::entries(&b.st, false).unwrap().len(), 4, "without the calls, which are of no project");

    let bar = status_bar(&b.st).unwrap();
    let chip = |id: &str| bar.iter().find(|s| s.project.id == id).unwrap();
    assert_eq!((chip(&web).state.as_str(), chip(&web).waiting), ("asks", 1));
    assert_eq!((chip(&api).state.as_str(), chip(&api).waiting), ("hold", 3), "the item of two projects isn't counted here too");
    assert_eq!((chip(&blog).state.as_str(), chip(&blog).waiting), ("idle", 0));
    // the bar's total is the list's, less the call of no project
    assert_eq!(bar.iter().map(|s| s.waiting).sum::<i64>() as usize + 1, waiting::waiting(&b.st).await.unwrap().len());
}

#[test]
fn a_card_dealt_with_leaves_a_note_line_in_the_main_chat() {
    let tmp = tempfile::tempdir().unwrap();
    let b = board(tmp.path());
    let api = b.project("shop-api", "API");
    let card = b.card(&api, "Orders endpoint", Some("review"), true);
    let id = b.identifier(&card);
    for done in ["merged", "sent_back", "continued", "cleared"] {
        waiting::done(&b.st, &card, done).unwrap();
    }
    let notes = b.notes();
    assert_eq!(notes.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>(), [format!("You merged {id}"), format!("You sent {id} back"),
        format!("You ran the command for {id}, and its run goes on"), format!("You cleared the hold on {id}")]);
    assert_eq!(notes[0].1, json!({"kind": "waiting_done", "done": "merged", "card": card}), "what the note is about, for the chat page");

    let why = waiting::done(&b.st, &card, "deleted").unwrap_err();
    assert_eq!(why, "deleted isn't something done with a card that waits");
    assert!(waiting::done(&b.st, "no-such-card", "merged").is_err(), "a card that isn't there");
    assert_eq!(b.notes().len(), 4, "neither wrote a line");
    assert_eq!(waiting::done_line("merged", "API-41").as_deref(), Some("You merged API-41"), "the card's own words");
}

#[test]
fn without_a_main_chat_nothing_is_written() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    let p = projects::create(&st.db, &st.you_id, ProjectInput { name: "shop-api".into(), key: "API".into(), ..Default::default() }).unwrap();
    let card = tasks::create(&st.db, &st.you_id, TaskInput { project_id: p, title: "Orders".into(), ..Default::default() }).unwrap();
    assert_eq!(chat::main_thread_id(&st.db).unwrap(), None);
    assert_eq!(waiting::done(&st, &card, "merged"), Ok(()));
    assert_eq!(chat::main_thread_id(&st.db).unwrap(), None, "no chat made for it");
}

#[tokio::test]
async fn a_device_reads_waiting_and_says_what_it_did_as_the_window_does() {
    let tmp = tempfile::tempdir().unwrap();
    let b = board(tmp.path());
    let api = b.project("shop-api", "API");
    let card = b.card(&api, "Orders endpoint", Some("review"), true);
    let app = tauri::test::mock_builder().manage(b.st.clone()).build(tauri::test::mock_context(tauri::test::noop_assets())).unwrap();
    let device = dispatch::handler(dispatch::tauri_runner(app.handle().clone()));
    let call = |scope: &str, cmd: &str, args: Value| {
        let (handler, st, cmd, scope) = (device.clone(), b.st.clone(), cmd.to_string(), scope.to_string());
        async move {
            let caller = Caller { device_id: "11111111-1111-4111-8111-111111111111".into(), name: "MacBook".into(), scope };
            tokio::task::spawn_blocking(move || handler(&st, &caller, &cmd, &args)).await.unwrap().map_err(|(why, _)| why)
        }
    };
    let window = serde_json::to_value(list(&b.st).await).unwrap();
    assert_eq!(window.as_array().unwrap().len(), 1);
    for scope in ["full", "board"] {
        assert_eq!(call(scope, "waiting", json!({})).await.unwrap(), window, "{scope}: the window's list");
    }
    assert_eq!(call("board", "waiting_done", json!({"cardId": card, "done": "merged"})).await, Ok(Value::Null));
    assert_eq!(b.notes().iter().map(|(t, _)| t.clone()).collect::<Vec<_>>(), [format!("You merged {}", b.identifier(&card))]);
    assert!(call("full", "waiting_done", json!({"cardId": card, "done": "shipped"})).await.is_err());
}

// ---- the pull request of a card to review, as GitHub says (a fake gh) ----

/// Writes an executable script through a child `sh`, so this process never holds it open for writing (ETXTBSY).
#[cfg(unix)]
fn write_script(path: &Path, script: &str) {
    use std::io::Write;
    let mut sh = Command::new("sh").args(["-c", r#"cat > "$1" && chmod 755 "$1""#, "sh"]).arg(path)
        .stdin(std::process::Stdio::piped()).spawn().unwrap();
    sh.stdin.take().unwrap().write_all(script.as_bytes()).unwrap();
    assert!(sh.wait().unwrap().success(), "can't write {}", path.display());
}

/// A fake gh (as HT-29's): `pr view <n>` answers with dir/view-<n>.json, and fails like gh without it.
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

// Linux and macOS only: the fake gh is a shell script, which Windows can't start.
#[cfg(unix)]
#[tokio::test]
async fn a_card_to_review_carries_its_pull_request_and_qas_verdict_when_github_says() {
    let tmp = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let b = board(tmp.path());
    let gh = tmp.path().join("gh");
    settings::set(&b.st.db, "gh_bin", &fake_gh(&gh).to_string_lossy().to_string()).unwrap();
    let local = tmp.path().join("local-api");
    std::fs::create_dir_all(&local).unwrap();
    let api = projects::create(&b.st.db, &b.st.you_id, ProjectInput { name: "shop-api".into(), key: "API".into(), repo_path: Some(local.to_string_lossy().into()),
        repo_url: Some("https://github.com/acme/shop".into()), default_branch: Some("main".into()), ..Default::default() }).unwrap();
    let team_id = team::list(&b.st.db).unwrap()[0].id.clone();
    let qa = team::add_agent(&b.st.db, &b.st.you_id, &team_id, AgentInput { name: "QA Agent".into(), role_key: "qa".into(), ..Default::default() }).unwrap();

    // API-1 with pull request #212 that gh knows, API-2 with #213 that gh can't say, API-3 without one; all in Review for you
    let mut cards = vec![];
    for (title, pr) in [("Orders endpoint", Some(212)), ("Refunds", Some(213)), ("Invoices", None)] {
        let id = b.card(&api, title, None, false);
        b.st.db.write(None, |w| { w.conn().execute("UPDATE tasks SET branch=?2 WHERE id=?1", [id.as_str(), &format!("gizai/{title}")])?; Ok(()) }).unwrap();
        if let Some(n) = pr {
            gizai_core::pulls::record(&b.st.db, None, &id, &format!("https://github.com/acme/shop/pull/{n}"), "open", false).unwrap();
        }
        cards.push(id);
    }
    let r = runs::create(&b.st.db, &qa, &cards[0], "qa", "S1", "/x", "/x", "b", "/x/l1").unwrap();
    workflow::apply_outcome(&b.st.db, &r, Some(&Outcome { outcome: "qa_pass".into(), summary: String::new(), issues: vec![] })).unwrap();
    for c in &cards {
        tasks::update(&b.st.db, &b.st.you_id, c, TaskPatch { assignee_id: Some(b.st.you_id.clone()), ..Default::default() }).unwrap();
        tasks::move_to(&b.st.db, &b.st.you_id, c, &b.columns["review"], "m1").unwrap();
    }
    std::fs::write(gh.join("view-212.json"), json!({"number": 212, "url": "https://github.com/acme/shop/pull/212", "state": "OPEN", "isDraft": false,
        "headRefName": "gizai/Orders endpoint", "baseRefName": "main", "additions": 182, "deletions": 40, "changedFiles": 6, "statusCheckRollup": []}).to_string()).unwrap();

    let got = list(&b.st).await;
    assert_eq!(got.len(), 3);
    let of = |card: &str| got.iter().find(|w| w.id == format!("review:{card}")).unwrap_or_else(|| panic!("no entry for {card}"));
    let pr = of(&cards[0]).pull_request.clone().expect("#212's line");
    assert_eq!((pr.number, pr.added, pr.removed, pr.files, pr.qa.as_deref()), (212, 182, 40, 6, Some("passed")), "#212 · +182 −40 · 6 files, QA passed");
    let row = gizai_lib::pulls::rows_for(&b.st, &[cards[0].clone()]).await.unwrap();
    assert_eq!(pr.title, row[0].title, "the pull request's title as the rows under a Chief answer show it");
    let v = serde_json::to_value(of(&cards[0])).unwrap();
    // HT-70: with its link and where it is, from HT-83's PullRow
    assert_eq!(v["pullRequest"], json!({"number": 212, "title": row[0].title, "added": 182, "removed": 40, "files": 6, "qa": "passed",
        "url": "https://github.com/acme/shop/pull/212", "provider": "github"}), "camelCase, as types.ts");
    assert_eq!(of(&cards[1]).pull_request, None, "gh can't say its lines: no pull request line");
    assert_eq!(of(&cards[2]).pull_request, None, "no pull request");
    assert!(got.iter().all(|w| w.screenshots.is_none()), "no screenshots taken");
}
