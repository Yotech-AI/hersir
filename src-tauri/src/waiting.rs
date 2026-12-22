//! HT-12: what waits for you, as the blocks under "Waiting for you" at the end of the main chat (Figma frames 25 and 12), and
//! the status bar's count per project. Everything the Inbox listed, in one list, the oldest first:
//!
//! - what the Chief asks in the main chat (`chat::waiting_items`, HT-7): `question` or `approval`, with its ready answers;
//! - the calls of the Chief's that wait for Approve (`chat::chats_with_pending`, GA-102): `approval`, one per call;
//! - HT-45: what a project's Coordinator asks in its own thread (`chat::coordinator_items`) and its calls that wait for Approve
//!   there, with its project ("HT's Coordinator asks"); an answer or Approve here goes to its thread and continues it there;
//! - the cards of `tasks::needs_you`: `run_for_me` (on hold, its agent asks you to run commands), `hold` (on hold for
//!   you) and `review` (in Review, assigned to you, to no one or to an agent: HT-83; HT-93: while its pull request isn't
//!   merged or closed), with the pull request when GitHub or Bitbucket can say. HT-93: a card in Deploy has no entry (no
//!   `deploy` kind): deploying is your own later step, on the board.
//!
//! - HT-17: what the CLI of the Chief's or a Coordinator's answer asks before a tool runs that your own CLI settings don't
//!   allow (`asks::open`): `permission`, "The Chief asks to run a command" with the command (`commands`), or "HT's
//!   Coordinator asks to use WebFetch" with what for (`text`) and its project.
//! - HT-19: the questions of the agents' runs whether a tool may run, which their CLI's own settings don't allow
//!   (`runs::open_asks`): `permission`, naming the agent and the card, with the command (`commands`) or what the tool is
//!   for (`text`).
//!
//! An entry's `id` says what it is, so its buttons can act on it: a Chief item is its message's id; a call that waits is
//! `call:<pending action id>`; a card's entry is `<kind>:<card id>`; a question whether a tool may run is
//! `permission:<run id>:<request id>` (`answer_permission`). Its `card.id` is the card's identifier ("SITE-44"), which the
//! UI shows and opens.
use std::collections::HashMap;

use gizai_core::model::Task;
use gizai_core::{chat as core_chat, pending as core_pending, tasks};
use serde::Serialize;

use crate::AppState;
use crate::status_bar::Waits;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Named {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CardRef {
    /// The card's identifier ("SITE-44").
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PullRequest {
    pub number: u64,
    pub title: String,
    pub added: u64,
    pub removed: u64,
    pub files: u64,
    /// QA's latest verdict on the card: passed or failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub qa: Option<String>,
    /// HT-70: its link on GitHub or Bitbucket, which opens it in the browser.
    pub url: String,
    /// HT-70: where it is: github or bitbucket (`PullRow::provider`, HT-83).
    pub provider: String,
}

/// HT-70: a card an entry is about, with its open pull request (open or draft) when it has one; None otherwise. Under
/// each block as a row: the card as a chip, its pull request as a link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    pub card: CardRef,
    pub pull_request: Option<PullRequest>,
}

/// One entry of `waiting()` (contract HT-12).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Waiting {
    pub id: String,
    /// question | approval | permission | run_for_me | hold | review
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<Named>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<CardRef>,
    /// "website asks", "shop-api asks you to run a command"
    pub title: String,
    /// The question, or why the card is on hold.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Ready answers, at most three.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answers: Option<Vec<String>>,
    /// HT-81: for an ask (question, approval): the ready answer the one who asked marked, 1 for the first, null when none. Left
    /// out of every other entry.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recommended: Option<Option<i64>>,
    /// Chief questions: question, approval: what it asks when that is more than plain answers (`chat::Ask::questions`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub questions: Option<Vec<gizai_core::chat::Question>>,
    /// run_for_me: what its agent asks you to run.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commands: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pull_request: Option<PullRequest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screenshots: Option<u64>,
    pub since: i64,
    /// HT-70: every card the entry is about, each with its open pull request: the card of a hold, review,
    /// run_for_me or permission entry; the cards a question or an approval names. Empty when it is about no card.
    pub links: Vec<Link>,
}

/// HT-70: the links of an entry about `cards`, each without its pull request yet (`waiting` adds it).
pub fn links_of<'a>(cards: impl IntoIterator<Item = &'a CardRef>) -> Vec<Link> {
    cards.into_iter().map(|c| Link { card: c.clone(), pull_request: None }).collect()
}

/// HT-70: the cards a question or an approval names, in its order: each card that is still there, by its id
/// (`task_ids`); without ids, its identifiers (`tasks`) with no title.
fn asked_cards(ask: &core_chat::Ask, cards: &mut HashMap<String, Option<Task>>, st: &AppState) -> Vec<CardRef> {
    if ask.task_ids.is_empty() {
        return ask.tasks.iter().map(|id| CardRef { id: id.clone(), title: String::new() }).collect();
    }
    ask.task_ids.iter()
        .filter_map(|id| cards.entry(id.clone()).or_insert_with(|| tasks::get(&st.db, id).ok()).clone())
        .map(|t| CardRef { id: t.identifier, title: t.title })
        .collect()
}

/// HT-70: the pull request of a link, from a row of `pulls::rows_for`: only an open one (open or draft) with a number.
/// The lines and files GitHub or Bitbucket didn't say are 0 (a link shows only its number).
pub fn link_pull(r: &crate::pulls::PullRow) -> Option<PullRequest> {
    if !matches!(r.state.as_str(), "open" | "draft") {
        return None;
    }
    Some(PullRequest {
        number: r.number?, title: r.title.clone(), added: r.additions.unwrap_or(0), removed: r.deletions.unwrap_or(0),
        files: r.files.unwrap_or(0), qa: r.qa.clone(), url: r.url.clone(), provider: r.provider.clone(),
    })
}

/// At most this many ready answers show on a block.
pub const ANSWERS_SHOWN: usize = 3;

/// An entry's head: "website asks", or "The Chief asks" when it is about no project's card.
fn asks_title(project: Option<&Named>, kind: &str) -> String {
    match (project, kind) {
        (Some(p), "approval") => format!("{} asks for your OK", p.name),
        (None, "approval") => "The Chief asks for your OK".into(),
        (Some(p), _) => format!("{} asks", p.name),
        (None, _) => "The Chief asks".into(),
    }
}

/// HT-45: the head of what a project's Coordinator asks, by its project's key: "HT's Coordinator asks", "HT's Coordinator asks
/// for your OK".
pub fn coordinator_title(key: &str, kind: &str) -> String {
    match kind {
        "approval" => format!("{key}'s Coordinator asks for your OK"),
        _ => format!("{key}'s Coordinator asks"),
    }
}

/// HT-45: the project whose Coordinator's own thread `thread_id` is; None for the Chief's chats.
fn coordinated(st: &AppState, thread_id: &str) -> Option<gizai_core::model::Project> {
    let id = gizai_core::coordinator::thread_project(&st.db, thread_id).ok().flatten()?;
    gizai_core::projects::get(&st.db, &id).ok()
}

/// The head of a card's entry, by its kind.
pub fn card_title(kind: &str, project: &str, commands: usize) -> String {
    match kind {
        "run_for_me" if commands == 1 => format!("{project} asks you to run a command"),
        "run_for_me" => format!("{project} asks you to run {commands} commands"),
        "review" => format!("{project} is ready for your review"),
        _ => format!("{project} has a card on hold"),
    }
}

/// A card's entry kind: run_for_me, hold or review (HT-93: `tasks::needs_you` has no card for being in Deploy). HT-86: a card
/// in Review on the hold a conflict of its pull request put on it (`Task::held_for_conflict`) stays a review entry: its
/// project's Coordinator sends it back to QA, so it doesn't wait for you as a hold.
pub fn card_kind(t: &Task) -> &'static str {
    if t.hold.is_some() && !t.held_for_conflict() {
        if t.run_for_me.is_empty() { "hold" } else { "run_for_me" }
    } else {
        "review"
    }
}

/// A card's entry, without its pull request (`waiting` adds it).
pub fn card_entry(t: &Task) -> Waiting {
    let kind = card_kind(t);
    let project = t.project_id.clone().map(|id| Named { id, name: t.project_name.clone().unwrap_or_default() });
    let name = project.as_ref().map(|p| p.name.as_str()).filter(|n| !n.is_empty()).unwrap_or("A project");
    let held = kind == "hold" || kind == "run_for_me";
    let card = CardRef { id: t.identifier.clone(), title: t.title.clone() };
    Waiting {
        id: format!("{kind}:{}", t.id),
        kind: kind.into(),
        title: card_title(kind, name, t.run_for_me.len()),
        project,
        links: links_of([&card]),
        card: Some(card),
        text: if held { t.hold_reason.clone().filter(|r| !r.trim().is_empty()) } else { None },
        answers: None,
        recommended: None,
        questions: None,
        commands: if kind == "run_for_me" { Some(t.run_for_me.clone()) } else { None },
        pull_request: None,
        screenshots: None,
        since: if held { t.hold_at.unwrap_or(t.updated_at) } else { t.updated_at },
    }
}

/// HT-17: the entry of a question of the Chief's or a Coordinator's answer whether a tool may run: "The Chief asks to run a
/// command" with the command, or "HT's Coordinator asks to use Write" with what for, and the Coordinator's project.
pub fn ask_entry(a: &crate::asks::OpenAsk) -> Waiting {
    let command = a.ask.command();
    Waiting {
        id: format!("permission:{}:{}", a.run_id, a.ask.request_id),
        kind: "permission".into(),
        project: a.project.as_ref().map(|p| Named { id: p.id.clone(), name: p.name.clone() }),
        card: None,
        title: crate::asks::title(&a.ask, a.project.as_ref()),
        text: if command.is_some() { None } else { Some(a.ask.what()) },
        answers: None,
        recommended: None,
        questions: None,
        commands: command.map(|c| vec![c]),
        pull_request: None,
        screenshots: None,
        since: a.ask.since,
        links: vec![],
    }
}

/// HT-19: the entry of a run's question whether a tool may run, on the card `card` (None: it is gone): "Backend Agent asks
/// to run a command" with the command, or "QA Agent asks to use Write" with what for.
pub fn permission_entry(a: &crate::runs::OpenAsk, card: Option<&Task>) -> Waiting {
    let command = a.ask.command();
    let card_ref = card.map(|t| CardRef { id: t.identifier.clone(), title: t.title.clone() });
    Waiting {
        id: format!("permission:{}:{}", a.run_id, a.ask.request_id),
        kind: "permission".into(),
        links: links_of(card_ref.iter()),
        project: card.and_then(|t| t.project_id.clone().map(|id| Named { id, name: t.project_name.clone().unwrap_or_default() })),
        card: card_ref,
        title: a.ask.title(&a.agent_name),
        text: if command.is_some() { None } else { Some(a.ask.what()) },
        answers: None,
        recommended: None,
        questions: None,
        commands: command.map(|c| vec![c]),
        pull_request: None,
        screenshots: None,
        since: a.ask.since,
    }
}

/// What waits, without asking GitHub. `calls`: with the calls that wait for Approve, which are of no project (the status bar
/// counts per project, so it leaves them out). Blocking.
pub fn entries(st: &AppState, calls: bool) -> Result<Vec<Waiting>, String> {
    let mut out = vec![];
    // the Chief's items, with the project and card of the first card they are about
    let items = core_chat::waiting_items(&st.db).map_err(|e| e.to_string())?;
    let mut cards: HashMap<String, Option<Task>> = HashMap::new();
    for i in &items {
        let first = i.ask.task_ids.first().and_then(|id| cards.entry(id.clone()).or_insert_with(|| tasks::get(&st.db, id).ok()).clone());
        let project = first.as_ref().and_then(|t| t.project_id.clone().map(|id| Named { id, name: t.project_name.clone().unwrap_or_default() }));
        let kind = if i.ask.kind == "approval" { "approval" } else { "question" };
        let answers: Vec<String> = i.ask.answers.iter().take(ANSWERS_SHOWN).cloned().collect();
        let named = asked_cards(&i.ask, &mut cards, st);
        out.push(Waiting {
            id: i.id.clone(),
            kind: kind.into(),
            title: asks_title(project.as_ref(), kind),
            project,
            card: first.map(|t| CardRef { id: t.identifier, title: t.title })
                .or_else(|| i.ask.tasks.first().map(|id| CardRef { id: id.clone(), title: i.ask.title.clone() })),
            text: Some(if i.body_md.trim().is_empty() { i.ask.title.clone() } else { i.body_md.clone() }),
            answers: if answers.is_empty() { None } else { Some(answers) },
            recommended: Some(i.ask.recommended),
            questions: (!i.ask.questions.is_empty()).then(|| i.ask.questions.clone()),
            commands: None,
            pull_request: None,
            screenshots: None,
            since: i.created_at,
            links: links_of(&named),
        });
    }
    // HT-45: what a project's Coordinator asked in its own thread, with its project: your answer here goes there
    // (`chat::send_answer`)
    for i in core_chat::coordinator_items(&st.db).map_err(|e| e.to_string())? {
        let Some(project) = coordinated(st, &i.thread_id) else { continue };
        let first = i.ask.task_ids.first().and_then(|id| cards.entry(id.clone()).or_insert_with(|| tasks::get(&st.db, id).ok()).clone());
        let kind = if i.ask.kind == "approval" { "approval" } else { "question" };
        let answers: Vec<String> = i.ask.answers.iter().take(ANSWERS_SHOWN).cloned().collect();
        let named = asked_cards(&i.ask, &mut cards, st);
        out.push(Waiting {
            id: i.id.clone(),
            kind: kind.into(),
            title: coordinator_title(&project.key, kind),
            project: Some(Named { id: project.id, name: project.name }),
            card: first.map(|t| CardRef { id: t.identifier, title: t.title })
                .or_else(|| i.ask.tasks.first().map(|id| CardRef { id: id.clone(), title: i.ask.title.clone() })),
            text: Some(if i.body_md.trim().is_empty() { i.ask.title.clone() } else { i.body_md.clone() }),
            answers: if answers.is_empty() { None } else { Some(answers) },
            recommended: Some(i.ask.recommended),
            questions: (!i.ask.questions.is_empty()).then(|| i.ask.questions.clone()),
            commands: None,
            pull_request: None,
            screenshots: None,
            since: i.created_at,
            links: links_of(&named),
        });
    }
    // the calls that wait for Approve, one entry each. HT-45: a Coordinator's, kept in its own thread, with its project.
    let chats = if calls { core_chat::chats_with_pending(&st.db).map_err(|e| e.to_string())? } else { vec![] };
    for chat in chats {
        let project = coordinated(st, &chat.id);
        for a in core_pending::waiting(&st.db, &chat.id).map_err(|e| e.to_string())?.into_iter().filter(|a| a.status == "pending") {
            let line = crate::tools::preview::preview(st, &a.actor_id, &a.thread_id, &a.tool, &a.args).line;
            out.push(Waiting {
                id: format!("call:{}", a.id),
                kind: "approval".into(),
                project: project.as_ref().map(|p| Named { id: p.id.clone(), name: p.name.clone() }),
                card: None,
                title: match &project {
                    Some(p) => format!("{}'s Coordinator waits for your OK", p.key),
                    None => "The Chief waits for your OK".into(),
                },
                text: Some(line),
                answers: None,
                recommended: None,
                questions: None,
                commands: None,
                pull_request: None,
                screenshots: None,
                since: a.created_at,
                links: vec![],
            });
        }
    }
    // HT-17: what the CLI of the Chief's or a Coordinator's answer asks before a tool runs
    for a in crate::asks::open(st) {
        out.push(ask_entry(&a));
    }
    // HT-19: what the agents' runs ask before a tool runs, with the card each run is on
    for a in crate::runs::open_asks(st) {
        let card = cards.entry(a.task_id.clone()).or_insert_with(|| tasks::get(&st.db, &a.task_id).ok()).clone();
        out.push(permission_entry(&a, card.as_ref()));
    }
    // the cards that need you
    for t in tasks::needs_you(&st.db, &st.you_id).map_err(|e| e.to_string())? {
        out.push(card_entry(&t));
    }
    out.sort_by(|a, b| a.since.cmp(&b.since).then_with(|| a.id.cmp(&b.id)));
    Ok(out)
}

/// HT-13: how many things wait for you, as `waiting()` lists them, without reading them in full: the count beside this
/// computer in Settings → Hersir Cloud → Computers, and get_overview's `waiting`. Blocking.
pub fn count(st: &AppState) -> Result<usize, String> {
    let items = core_chat::waiting_items(&st.db).map_err(|e| e.to_string())?.len();
    let calls: usize = core_chat::chats_with_pending(&st.db).map_err(|e| e.to_string())?.iter()
        .map(|c| c.pending_actions.max(0) as usize).sum();
    let cards = tasks::needs_you(&st.db, &st.you_id).map_err(|e| e.to_string())?.len();
    // HT-17: and the questions of the Chief's and the Coordinators' answers whether a tool may run
    Ok(items + calls + cards + crate::asks::count(st))
}

/// HT-12: `waiting()`, the oldest first: `entries` with the pull request of each card to review (GitHub or Bitbucket
/// asked as the rows under a Chief answer ask it, `pulls::rows_for`) and the screenshots of its newest round.
/// HT-70: and each link's open pull request, found the same way in the same call: the cards to review go first, so GitHub
/// or Bitbucket is asked about them before the other cards (`pulls::ROWS_ASKED`).
pub async fn waiting(st: &AppState) -> Result<Vec<Waiting>, String> {
    let s = st.clone();
    let mut list = tokio::task::spawn_blocking(move || entries(&s, true)).await.map_err(|e| e.to_string())??;
    let ids: Vec<String> = list.iter().filter(|w| w.kind == "review").filter_map(card_id).collect();
    let mut asked = ids.clone();
    for w in &list {
        for l in &w.links {
            if !asked.contains(&l.card.id) {
                asked.push(l.card.id.clone());
            }
        }
    }
    if asked.is_empty() {
        return Ok(list);
    }
    let rows = crate::pulls::rows_for(st, &asked).await.unwrap_or_default();
    for w in &mut list {
        for l in &mut w.links {
            l.pull_request = rows.iter().find(|r| r.identifier == l.card.id).and_then(link_pull);
        }
    }
    if ids.is_empty() {
        return Ok(list);
    }
    let s = st.clone();
    let shots: HashMap<String, u64> = tokio::task::spawn_blocking(move || ids.iter()
        .map(|id| (id.clone(), gizai_core::screenshots::sets(&s.db, id).map(|sets| round_count(&sets)).unwrap_or(0))).collect())
        .await.unwrap_or_default();
    for w in &mut list {
        let Some(id) = card_id(w) else { continue };
        if w.kind != "review" {
            continue;
        }
        // the pull request when GitHub or Bitbucket said its number, lines and files
        if let Some(r) = rows.iter().find(|r| r.task_id == id)
            && let (Some(number), Some(added), Some(removed), Some(files)) = (r.number, r.additions, r.deletions, r.files) {
            w.pull_request = Some(PullRequest {
                number, title: r.title.clone(), added, removed, files, qa: r.qa.clone(), url: r.url.clone(), provider: r.provider.clone(),
            });
        }
        w.screenshots = shots.get(&id).copied().filter(|n| *n > 0);
    }
    Ok(list)
}

/// The card id of a card's entry (`<kind>:<card id>`).
fn card_id(w: &Waiting) -> Option<String> {
    match w.kind.as_str() {
        "run_for_me" | "hold" | "review" => w.id.split_once(':').map(|(_, id)| id.to_string()),
        _ => None,
    }
}

/// The pictures of the newest round: the newest builder's set and QA's sets after it (as lib/screenshots.ts's roundCount).
fn round_count(sets: &[gizai_core::screenshots::ScreenshotSet]) -> u64 {
    let builder = sets.iter().position(|s| s.role.as_deref() != Some("qa"));
    let round = match builder {
        Some(i) => &sets[..=i],
        None => sets,
    };
    round.iter().map(|s| s.shots.len() as u64).sum()
}

/// HT-17 (HT-19): your answer to a question whether a tool may run under Waiting for you (`permission:<run id>:<request
/// id>`): `allow`, `always` or `deny`, to the live answer of the Chief's or a Coordinator's that asked (`asks::answer`),
/// otherwise to the agent's run on a card that asked (`runs::answer`).
pub fn answer_permission(st: &AppState, run_id: &str, request_id: &str, answer: &str) -> Result<(), String> {
    if crate::asks::has(st, run_id) {
        crate::asks::answer(st, run_id, request_id, answer)
    } else {
        crate::runs::answer(st, run_id, request_id, answer)
    }
}

/// The status bar's count per project (HT-12): the entries of `waiting()` of each project, as asks (question, approval,
/// permission), held (hold, run_for_me) and review.
pub fn per_project(list: &[Waiting]) -> HashMap<String, Waits> {
    let mut out: HashMap<String, Waits> = HashMap::new();
    for w in list {
        let Some(p) = &w.project else { continue };
        let n = out.entry(p.id.clone()).or_default();
        match w.kind.as_str() {
            "hold" | "run_for_me" => n.held += 1,
            "review" => n.review += 1,
            _ => n.asks += 1,
        }
    }
    out
}

/// What you did with a card's block (`waiting_done`), and the line that stays in the main chat once the block has left.
pub fn done_line(done: &str, identifier: &str) -> Option<String> {
    Some(match done {
        "merged" => format!("You merged {identifier}"),
        "sent_back" => format!("You sent {identifier} back"),
        "continued" => format!("You ran the command for {identifier}, and its run goes on"),
        "cleared" => format!("You cleared the hold on {identifier}"),
        _ => return None,
    })
}

/// HT-12: a block of a card under Waiting for you was dealt with (`done`: merged, sent_back, continued or cleared): a note
/// line in the main chat says so ("You merged API-41"). Only you see it: the Chief's next answer doesn't hear it. Without
/// a main chat (no Chief yet) nothing is written.
pub fn done(st: &AppState, card_id: &str, done: &str) -> Result<(), String> {
    let card = tasks::get(&st.db, card_id).map_err(|e| e.to_string())?;
    let line = done_line(done, &card.identifier).ok_or_else(|| format!("{done} isn't something done with a card that waits"))?;
    let Some(main) = core_chat::main_thread_id(&st.db).map_err(|e| e.to_string())? else { return Ok(()) };
    crate::chat::note(st, &main, &line, serde_json::json!({"kind": "waiting_done", "done": done, "card": card.id}));
    Ok(())
}
