//! Desktop notifications (Settings → Notifications): Gizai tells you when something needs you, also while its window
//! is hidden. Four kinds, each with its own switch, all on by default:
//! - a card goes on hold, and a card lands in Review assigned to you, to no one or to an agent (HT-83: another person's stays
//!   theirs): the cards in the Inbox (`tasks::needs_you`). HT-93: a card in Deploy doesn't notify ("is merged and waits for
//!   deploy" is gone): deploying is your own later step, on the board;
//! - the Chief asks you something in the main chat, a question or an approval (HT-7, `chat::waiting_items`), and a chat gets
//!   calls of the Chief's that wait for your approval (GA-102, `chat::chats_with_pending`);
//! - an answer in a chat ends while Gizai's window is hidden or not focused (`answered`).
//!
//! HT-19: an agent's run that asks you before a tool runs (`run_asks`) notifies too, under the switch for cards on hold.
//! HT-86: a card in Review on the hold a conflict of its pull request put on it (`Task::held_for_conflict`) doesn't notify as
//! on hold: its project's Coordinator sends it back to QA.
//!
//! The Chief merging a card's pull request (`lead_merged`, GA-86) notifies too, under the switch for cards waiting
//! for your review.
//!
//! The Inbox is looked at again when tasks or chats change (`poke`; a burst of changes is one look, at most one every
//! few seconds), and each item that is new since the last look notifies (`new_items`). At start, what is in the Inbox
//! counts as seen, and an item notifies again only after it left the Inbox and came back.
//!
//! Every notification goes through `AppState::desktop`: the real one (`real`) shows it with notify-rust and, on a
//! click, shows the window on the card or the chat (Linux and Windows; on macOS a notification only informs). Tests set
//! their own, so no test shows a notification.
//!
//! GA-399: the Chief's chats also go to the paired phones as sealed pushes (`remote::push`), from the same places: a new
//! question or approval (`look`, under its switch), "The Chief answered" (`answered`, under its switch and while
//! the window is out of sight, as on the desktop), and "The Chief waits for your OK" when an answer leaves calls waiting
//! for your OK or cards on hold for your OK (`answered`, under no switch; each call or hold once, `waiting_for_ok`).
//! HT-154: three more go to the phones, each under that phone's own switch on this computer (`remote::push::Kinds`), not
//! under the desktop's: an agent's run that asks you before a tool runs and a card that lands in Review waiting for your
//! review, both new in a look (`look`, with the desktop's texts), and a card's run that ends failed (`run_failed`), which
//! the desktop doesn't notify.
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gizai_core::db::Db;
use gizai_core::{chat, settings, tasks};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::AppState;
use crate::chat::TurnSummary;
use crate::remote::push::PushKind;

/// A burst of changes (a run that ends moves its card, comments on it and may hold it) is one look: the look waits this
/// long after a change, so there is at most one look every few seconds.
pub const GROUP: Duration = Duration::from_secs(3);
/// A hold reason in a notification's first line is cut to about this many characters.
const REASON_CHARS: usize = 80;
/// The text under the first line (the start of an answer, why it failed) is cut to about this many characters.
const BODY_CHARS: usize = 160;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// An open card went on hold.
    Hold,
    /// A card landed in Review and waits for your review (HT-83, HT-93).
    Waiting,
    /// The Chief asks you something: a question or an approval.
    LeadAsks,
    /// An answer in a chat ended while Gizai's window was out of sight.
    LeadAnswered,
    /// The Chief merged a card's pull request (GA-86). Under the Waiting switch: the card no longer waits for your review.
    LeadMerged,
    /// Another computer this one uses is back (*Tell me when PC is back*, GA-374): asked for on its offline page, so
    /// under no switch.
    HostBack,
    /// HT-148: a signed-in phone asks this computer to add it, while the window is out of sight: the window asks with the
    /// two numbers, so under no switch.
    PairRequest,
}

/// One desktop notification: its first line, the text under it (may be empty), and what a click opens: `#/task/<id>`,
/// `#/chat/<id>` or, for what the Chief asks you (HT-7) and an agent run's question (HT-62), `#/chat?item=<id>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    pub kind: Kind,
    pub title: String,
    pub body: String,
    pub route: String,
}

/// Something in the Inbox, and the notification it gives. `key` names it: while the same key is in the Inbox, it is the
/// same item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub key: String,
    pub notice: Notice,
}

/// The switches in Settings → Notifications, one per kind; all on by default. Kept in the settings table
/// (`notify_hold`, `notify_waiting`, `notify_lead_asks`, `notify_lead_answered`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Switches {
    pub hold: bool,
    pub waiting: bool,
    pub lead_asks: bool,
    pub lead_answered: bool,
}

impl Default for Switches {
    fn default() -> Self {
        Switches { hold: true, waiting: true, lead_asks: true, lead_answered: true }
    }
}

impl Switches {
    pub fn on(&self, kind: Kind) -> bool {
        match kind {
            Kind::Hold => self.hold,
            Kind::Waiting | Kind::LeadMerged => self.waiting,
            Kind::LeadAsks => self.lead_asks,
            Kind::LeadAnswered => self.lead_answered,
            Kind::HostBack | Kind::PairRequest => true,
        }
    }

    fn keyed(&self) -> [(&'static str, bool); 4] {
        [("notify_hold", self.hold), ("notify_waiting", self.waiting), ("notify_lead_asks", self.lead_asks), ("notify_lead_answered", self.lead_answered)]
    }
}

/// The switches as saved; a switch that was never saved is on.
pub fn switches(db: &Db) -> Switches {
    let on = |key: &str| settings::get::<bool>(db, key).ok().flatten().unwrap_or(true);
    Switches { hold: on("notify_hold"), waiting: on("notify_waiting"), lead_asks: on("notify_lead_asks"), lead_answered: on("notify_lead_answered") }
}

pub fn save_switches(db: &Db, s: &Switches) -> Result<(), String> {
    for (key, on) in s.keyed() {
        settings::set(db, key, &on).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// How Gizai reaches the desktop. `open_state` starts with `silent`; `run` sets the real one (`real`), and tests set
/// their own.
#[derive(Clone)]
pub struct Desktop {
    /// Shows a notification: every notification goes through here.
    pub show: Arc<dyn Fn(Notice) + Send + Sync>,
    /// Whether Gizai's window is hidden, minimised or not focused ("The Chief answered" only notifies then).
    pub away: Arc<dyn Fn() -> bool + Send + Sync>,
}

impl Desktop {
    /// Shows nothing. There is no window, so it counts as away.
    pub fn silent() -> Desktop {
        Desktop { show: Arc::new(|_| {}), away: Arc::new(|| true) }
    }
}

/// The Inbox as the last look saw it, and the poke that asks for a new look.
#[derive(Default)]
pub struct Watch {
    /// The keys of the items in the Inbox at the last look; None before the first look.
    seen: Mutex<Option<HashSet<String>>>,
    poke: tokio::sync::Notify,
    /// GA-399: per chat, what waited for your OK when its last answer ended (`waiting_for_ok`'s keys): the phone is told
    /// only of what is new since.
    ok_told: Mutex<HashMap<String, HashSet<String>>>,
}

/// Tasks or chats changed: `watch` looks at the Inbox again soon.
pub fn poke(st: &AppState) {
    st.inbox.poke.notify_one();
}

/// The comparison: of the items now in the Inbox (`now`), those that weren't there at the last look (`seen`, their
/// keys), in `now`'s order; and what counts as seen from now on (the keys of `now`). An item that left the Inbox and
/// came back is new again: the look in between no longer saw it. An item twice in `now` counts once.
pub fn new_items(seen: &HashSet<String>, now: Vec<Item>) -> (Vec<Item>, HashSet<String>) {
    let mut keys = HashSet::new();
    let fresh = now.into_iter().filter(|i| keys.insert(i.key.clone()) && !seen.contains(&i.key)).collect();
    (fresh, keys)
}

/// HT-7: what the key of something the Chief asked you starts with (`inbox`); its message's id follows.
const ASKED: &str = "item:";

/// What is in the Inbox now, as items: a card on hold (keyed by when its hold was set, so a new hold is a new item),
/// a card waiting for your review in Review (keyed by the column's kind; HT-93: a card in Deploy is no item),
/// what the Chief asked you that waits for you (HT-7: keyed by its message), and a chat with calls of the Chief's that wait
/// for your approval (GA-102: keyed by the chat, so it notifies again only after its calls were all approved or discarded and
/// new ones came).
/// A card in Review that is also on hold is both.
pub fn inbox(db: &Db, you_id: &str) -> Result<Vec<Item>, String> {
    let mut items = vec![];
    // HT-139: you here, and your member actors in the workspaces open here
    let yous = gizai_core::cloud_copy::you_ids(db, you_id);
    for t in tasks::needs_you(db, you_id).map_err(|e| e.to_string())? {
        let route = format!("#/task/{}", t.id);
        // A card whose question is with the Chief (GA-70) doesn't need you yet: it notifies if the Chief asks you. HT-86: nor
        // does a card in Review on a conflict's hold: its project's Coordinator sends it back to QA.
        if let Some(hold) = t.hold.as_ref().filter(|_| !t.with_lead && !t.held_for_conflict()) {
            let why = t.hold_reason.as_deref().map(str::trim).filter(|r| !r.is_empty())
                .map(|r| short(r, REASON_CHARS)).unwrap_or_else(|| hold_name(hold).into());
            items.push(Item {
                key: format!("hold:{}:{}", t.id, t.hold_at.unwrap_or_default()),
                notice: Notice { kind: Kind::Hold, title: format!("{} is on hold: {why}", t.identifier), body: t.title.clone(), route: route.clone() },
            });
        }
        // HT-83: in Review assigned to you, to no one or to an agent; HT-93: while its pull request isn't merged or closed
        if !yous.iter().any(|y| tasks::waits_for_you(&t, y)) {
            continue;
        }
        let title = format!("{} waits for your review", t.identifier);
        items.push(Item {
            key: format!("waiting:{}:{}", t.id, t.state_category),
            notice: Notice { kind: Kind::Waiting, title, body: t.title, route },
        });
    }
    for i in chat::waiting_items(db).map_err(|e| e.to_string())? {
        let what = if i.ask.kind == "approval" { "Approval for" } else { "Question about" };
        let body = match i.ask.tasks.is_empty() {
            true => what.split(' ').next().unwrap_or_default().to_string(),
            false => format!("{what} {}", i.ask.tasks.join(", ")),
        };
        items.push(Item {
            key: format!("{ASKED}{}", i.id),
            notice: Notice { kind: Kind::LeadAsks, title: format!("The Chief asks: {}", i.ask.title), body, route: format!("#/chat?item={}", i.id) },
        });
    }
    // GA-102: a chat with calls of the Chief's that wait for your approval (after a tool from outside Gizai).
    for c in chat::chats_with_pending(db).map_err(|e| e.to_string())? {
        let n = c.pending_actions;
        items.push(Item {
            key: format!("pending:{}", c.id),
            notice: Notice { kind: Kind::LeadAsks, title: format!("The Chief waits for your OK: {}", c.title),
                             body: if n == 1 { "1 action to approve or discard".into() } else { format!("{n} actions to approve or discard") },
                             route: format!("#/chat/{}", c.id) },
        });
    }
    Ok(items)
}

/// HT-19: what the agents' runs ask you before a tool runs (`runs::open_asks`), each an item keyed by its run and question,
/// under the switch for cards on hold (its run waits for you as a held card does): "SITE-44: Backend Agent asks to run a
/// command", with the command. A click opens the chat at its block under Waiting for you (HT-62: `#/chat?item=<its id>`,
/// which also shows it again when it was hidden for later).
pub fn run_asks(st: &AppState) -> Vec<Item> {
    crate::runs::open_asks(st).into_iter().map(|a| {
        let card = tasks::get(&st.db, &a.task_id).map(|t| t.identifier).unwrap_or_default();
        let title = a.ask.title(&a.agent_name);
        let key = format!("{RUN_ASKS}{}:{}", a.run_id, a.ask.request_id);
        Item {
            notice: Notice {
                kind: Kind::Hold,
                title: if card.is_empty() { title } else { format!("{card}: {title}") },
                body: short(&a.ask.what(), BODY_CHARS),
                route: format!("#/chat?item={key}"),
            },
            key,
        }
    }).collect()
}

/// HT-154: what the key of an agent run's question starts with (`run_asks`).
const RUN_ASKS: &str = "permission:";

/// HT-154: a card's run ended failed (`runs::finish_run`): the phones hear "SITE-44: Backend Agent's run failed", with
/// why, and a tap opens the card. Only under each phone's own switch for it (`runFailed`, off until the phone turns it on);
/// the desktop shows nothing for it. Nothing while Gizai quits. Returns the devices it goes to.
pub fn run_failed(st: &AppState, task_id: &str, agent_name: &str, error: Option<&str>) -> Vec<String> {
    if crate::runs::is_closing(st) || !crate::remote::push::wanted(st) {
        return vec![];
    }
    let card = tasks::get(&st.db, task_id).map(|t| t.identifier).unwrap_or_default();
    let agent = if agent_name.trim().is_empty() { "An agent" } else { agent_name.trim() };
    let title = if card.is_empty() { format!("{agent}'s run failed") } else { format!("{card}: {agent}'s run failed") };
    let body = error.map(|e| short(e, BODY_CHARS)).unwrap_or_default();
    crate::remote::push::send(st, PushKind::RunFailed, &title, &body, &format!("#/task/{task_id}"))
}

/// A hold without a reason, in words (as on the card's Hold row).
fn hold_name(hold: &str) -> &'static str {
    match hold {
        "needs_decision" => "needs your decision",
        "stalled" => "stalled",
        "merge_conflict" => "merge conflict",
        "waiting_approval" => "waiting for approval",
        "rate_limited" => "rate limited",
        _ => "blocked",
    }
}

/// `text` on one line, cut on a word to about `max` characters.
fn short(text: &str, max: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max {
        return flat;
    }
    let cut: String = flat.chars().take(max).collect();
    let cut = match cut.rfind(' ') {
        Some(i) if i > max / 2 => cut[..i].to_string(),
        _ => cut,
    };
    format!("{}…", cut.trim_end_matches([',', '.', ':', ';', ' ']))
}

/// Looks at the Inbox, and notifies each item that is new since the last look and whose switch is on. The first look
/// only takes in what is there; a switched-off item still counts as seen. Nothing while Gizai quits. Returns the
/// notifications it sent.
pub fn look(st: &AppState) -> Vec<Notice> {
    if crate::runs::is_closing(st) {
        return vec![];
    }
    let mut now = match inbox(&st.db, &st.you_id) {
        Ok(items) => items,
        Err(e) => {
            eprintln!("hersir: notifications couldn't read what waits for you: {e}");
            return vec![];
        }
    };
    now.extend(run_asks(st));
    let fresh = {
        let mut seen = st.inbox.seen.lock().unwrap();
        let (fresh, keys) = new_items(seen.as_ref().unwrap_or(&HashSet::new()), now);
        let first = seen.replace(keys).is_none();
        if first {
            return vec![];
        }
        fresh
    };
    if fresh.is_empty() {
        return vec![];
    }
    let on = switches(&st.db);
    // GA-399: a new question or approval of the Chief's goes to the paired phones too, under the same switch
    if on.lead_asks {
        for i in fresh.iter().filter(|i| i.key.starts_with(ASKED)) {
            crate::remote::push::send(st, PushKind::LeadAsks, &i.notice.title, &i.notice.body, &i.notice.route);
        }
    }
    // HT-154: an agent's run that asks you before a tool runs, and a card in Review that waits for your review, under the
    // phone's own switches only
    for i in &fresh {
        // a tap on an agent's question opens it under Waiting for you, where the phone answers it (HT-152)
        let (kind, url) = if i.key.starts_with(RUN_ASKS) {
            (PushKind::AgentAsks, format!("#/waiting/{}", i.key))
        } else if i.notice.kind == Kind::Waiting {
            (PushKind::Review, i.notice.route.clone())
        } else {
            continue;
        };
        crate::remote::push::send(st, kind, &i.notice.title, &i.notice.body, &url);
    }
    let sent: Vec<Notice> = fresh.into_iter().map(|i| i.notice).filter(|n| on.on(n.kind)).collect();
    for n in &sent {
        (st.desktop.show)(n.clone());
    }
    sent
}

/// Watches the Inbox while Gizai runs: a first look at start (what is there counts as seen), then a look after each
/// poke, `GROUP` later, so a burst of changes is one look.
pub async fn watch(st: AppState) {
    let first = st.clone();
    let _ = tokio::task::spawn_blocking(move || look(&first)).await;
    loop {
        st.inbox.poke.notified().await;
        tokio::time::sleep(GROUP).await;
        let st2 = st.clone();
        let _ = tokio::task::spawn_blocking(move || look(&st2)).await;
    }
}

/// An answer in a chat ended (`chat::chain` returned: the answer and the messages queued after it are done). "The
/// Chief answered: <chat>" with the start of the answer, or "The Chief couldn't answer: <chat>" with why, when its
/// switch is on and Gizai's window is hidden, minimised or not focused; the paired phones get it as a push too (GA-399).
/// Whatever the switches say, the phones also hear "The Chief waits for your OK: <chat>" when the chat has calls or
/// cards waiting for your OK that are new since its last answer (`waiting_for_ok`). Nothing after Stop or while Gizai
/// quits. Returns the desktop notification it sent.
pub fn answered(st: &AppState, thread_id: &str, summary: &TurnSummary) -> Option<Notice> {
    let failed = match summary.status.as_str() {
        "succeeded" => false,
        "failed" | "timed_out" => true,
        _ => return None,
    };
    if crate::runs::is_closing(st) {
        return None;
    }
    let thread = chat::get_thread(&st.db, thread_id).ok()?;
    // GA-399: worked out only while a paired phone has pushes on. HT-11: from the chat's calls that held a card, not the
    // whole chat.
    if crate::remote::push::wanted(st) {
        let held = chat::held_calls(&st.db, thread_id).unwrap_or_default();
        if let Some(ok) = waiting_for_ok(st, &thread, &held) {
            crate::remote::push::send(st, PushKind::Approval, &ok.title, &ok.body, &ok.route);
        }
    }
    if !switches(&st.db).lead_answered || !(st.desktop.away)() {
        return None;
    }
    let n = if failed {
        Notice { kind: Kind::LeadAnswered, title: format!("The Chief couldn't answer: {}", thread.title),
                 body: summary.error.as_deref().map(|e| short(e, BODY_CHARS)).unwrap_or_default(), route: format!("#/chat/{thread_id}") }
    } else {
        // HT-11: from the chat's last messages, not the whole of it
        let messages = chat::last_said(&st.db, thread_id, None, ANSWER_LOOK).unwrap_or_default();
        // HT-7: not what it asked, in the answer or in a board check meanwhile: that notifies on its own (`look`). HT-73: nor a
        // summary of the boards Hersir posted by itself.
        let answer = messages.into_iter().rev()
            .find(|m| m.role == "agent" && m.item.is_none() && m.body_md.as_deref().is_some_and(|b| !b.trim().is_empty())
                  && !gizai_core::board_summary::is_summary(m.meta.as_ref()))
            .and_then(|m| m.body_md).map(|b| short(&b, BODY_CHARS)).unwrap_or_default();
        Notice { kind: Kind::LeadAnswered, title: format!("The Chief answered: {}", thread.title), body: answer, route: format!("#/chat/{thread_id}") }
    };
    (st.desktop.show)(n.clone());
    crate::remote::push::send(st, PushKind::LeadAnswered, &n.title, &n.body, &n.route);
    Some(n)
}

/// HT-11: how many of the chat's last messages (yours, the Chief's and notes) "The Chief answered" looks through for the
/// answer's text.
const ANSWER_LOOK: usize = 20;

/// The tools whose result says when they put a card on the hold that waits for your OK (`on_hold`, GA-312's
/// `task_done`).
const HOLDING: [&str; 3] = ["create_task", "move_task", "update_task"];

/// GA-399: "The Chief waits for your OK: <chat>", for the phones, when the chat `thread` has something waiting for your
/// OK that it didn't have when its last answer ended: a call of the Chief's to approve or discard (GA-102), or a card its
/// answers put on hold for your OK (GA-101) that is still on that hold. The text under it: "2 actions to approve or
/// discard" (GA-321's frame N), and for cards "GA-12 waits on hold for your OK" ("GA-12, GA-14 wait…"), both with " · "
/// between them. Each call, and each card's hold, is told once. Only the push says it: the desktop has its own "The Chief
/// waits for your OK" in the Inbox (`inbox`, of kind `LeadAsks` like this one), so this is never shown there. GA-418: with
/// the Chief's After the Chief uses a tool from outside Hersir on Auto, no call is kept and no card held for such a tool
/// (`tools::Cx::outside`), so there is none of those to tell; a call kept for an agent change (GA-323, GA-352) still is.
pub fn waiting_for_ok(st: &AppState, thread: &chat::ChatThread, messages: &[chat::ChatMessage]) -> Option<Notice> {
    let calls: Vec<String> = gizai_core::pending::waiting(&st.db, &thread.id).unwrap_or_default().into_iter()
        .filter(|a| a.status == "pending").map(|a| a.id).collect();
    // a card still on the hold the answer put on it, not on one put on later (a result without the hold's time counts)
    let cards: Vec<(String, String, Option<i64>)> = held_cards(messages).into_iter().filter_map(|(id, at)| {
        let t = tasks::get(&st.db, &id).ok()?;
        (t.waits_for_your_ok() && (at.is_none() || t.hold_at == at)).then(|| (id, t.identifier, t.hold_at.or(at)))
    }).collect();
    let keys: HashSet<String> = calls.iter().map(|id| format!("pending:{id}"))
        .chain(cards.iter().map(|(id, _, at)| format!("held:{id}:{}", at.unwrap_or_default()))).collect();
    let before = st.inbox.ok_told.lock().unwrap_or_else(|p| p.into_inner()).insert(thread.id.clone(), keys.clone()).unwrap_or_default();
    if keys.is_subset(&before) {
        return None;
    }
    let mut lines = vec![];
    match calls.len() {
        0 => {}
        1 => lines.push("1 action to approve or discard".to_string()),
        n => lines.push(format!("{n} actions to approve or discard")),
    }
    let names: Vec<&str> = cards.iter().map(|(_, identifier, _)| identifier.as_str()).collect();
    match names.len() {
        0 => {}
        1 => lines.push(format!("{} waits on hold for your OK", names[0])),
        _ => lines.push(format!("{} wait on hold for your OK", names.join(", "))),
    }
    Some(Notice { kind: Kind::LeadAsks, title: format!("The Chief waits for your OK: {}", thread.title), body: lines.join(" · "),
                  route: format!("#/chat/{}", thread.id) })
}

/// The cards the Chief's answers in a chat put on the hold that waits for your OK, from their create_task, move_task and
/// update_task results with `on_hold` (as the Chat page finds them, `src/lib/pending.ts`'s `heldCards`): each card's id
/// once, for the answer that held it last, with when that hold was set, when the result says.
fn held_cards(messages: &[chat::ChatMessage]) -> Vec<(String, Option<i64>)> {
    use serde_json::Value;
    let mut held: Vec<(String, Option<i64>)> = vec![];
    for m in messages {
        // GA-433: Hersir's own tool by either name, `mcp__hersir__<tool>` or `mcp__gizai__<tool>` in a chat from before
        let Some(name) = m.tool_name.as_deref().filter(|_| m.role == "tool").and_then(chat::own_tool) else { continue };
        if !HOLDING.contains(&name) {
            continue;
        }
        let Some(tool) = m.tool.as_ref().filter(|t| !t.get("isError").and_then(Value::as_bool).unwrap_or(false)) else { continue };
        let Some(result) = tool.get("result").and_then(Value::as_str).and_then(|r| serde_json::from_str::<Value>(r).ok()) else { continue };
        let task = result.get("task");
        let id = task.and_then(|t| t.get("id")).and_then(Value::as_str);
        let (Some(_), Some(id)) = (result.get("on_hold").and_then(Value::as_str), id) else { continue };
        let at = task.and_then(|t| t.get("hold_at")).and_then(Value::as_i64);
        held.retain(|(h, _)| h != id);
        held.push((id.to_string(), at));
    }
    held
}

/// The Chief merged `task`'s pull request `number` (merge_pull_request, GA-86): "The Chief merged GA-12's pull
/// request #34", with the card's title, when the Waiting switch is on, also while Gizai's window shows, so you see every
/// merge. Nothing while Gizai quits. Returns what it sent.
pub fn lead_merged(st: &AppState, task: &gizai_core::model::Task, number: u64) -> Option<Notice> {
    if crate::runs::is_closing(st) || !switches(&st.db).waiting {
        return None;
    }
    let n = Notice { kind: Kind::LeadMerged, title: format!("The Chief merged {}'s pull request #{number}", task.identifier),
                     body: task.title.clone(), route: format!("#/task/{}", task.id) };
    (st.desktop.show)(n.clone());
    Some(n)
}

/// The real desktop: notify-rust, and Gizai's main window. In a headless test or screenshot run (`test_run`) a
/// notification is only written to stderr.
pub fn real(app: &AppHandle, test_run: bool) -> Desktop {
    let (a, b) = (app.clone(), app.clone());
    let show: Arc<dyn Fn(Notice) + Send + Sync> = if test_run {
        Arc::new(|n: Notice| eprintln!("hersir: notification (not shown in a test run): {} ({})", n.title, n.route))
    } else {
        Arc::new(move |n: Notice| {
            let app = a.clone();
            // Talking to the notification server blocks, and so does waiting for a click: on a thread of its own.
            let _ = std::thread::Builder::new().name("hersir-notification".into()).spawn(move || show_now(&app, n));
        })
    };
    Desktop { show, away: Arc::new(move || window_away(&b)) }
}

fn window_away(app: &AppHandle) -> bool {
    let Some(w) = app.get_webview_window("main") else { return true };
    !w.is_visible().unwrap_or(false) || w.is_minimized().unwrap_or(false) || !w.is_focused().unwrap_or(false)
}

/// A click on a notification: the window shows, on the card or the chat.
#[cfg(not(target_os = "macos"))]
fn open(app: &AppHandle, route: &str) {
    crate::show_main(app);
    // no route (a computer that is back): the window shows as it was
    if route.is_empty() {
        return;
    }
    if let (Some(w), Ok(hash)) = (app.get_webview_window("main"), serde_json::to_string(route)) {
        let _ = w.eval(format!("window.location.hash = {hash}"));
    }
}

/// At most this many notifications wait for a click at once (each on a thread, until the notification closes): beyond
/// it a notification only informs.
#[cfg(not(target_os = "macos"))]
const MAX_WAITING: usize = 32;

/// Linux (freedesktop notifications, such as mako on Omarchy): the notification has a default action, which a click
/// invokes (mako: a left click). This thread waits for it until the notification closes.
#[cfg(all(unix, not(target_os = "macos")))]
fn show_now(app: &AppHandle, n: Notice) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static WAITING: AtomicUsize = AtomicUsize::new(0);
    let mut note = notify_rust::Notification::new();
    // install.sh's icon and desktop entry, hersir.svg and hersir.desktop (gizai's before 0.17.0, GA-248)
    note.appname("Hersir").summary(&n.title).body(&body_text(&n.body)).icon("hersir")
        .hint(notify_rust::Hint::DesktopEntry("hersir".into()))
        .action("default", "Open");
    let handle = match note.show() {
        Ok(h) => h,
        Err(e) => {
            eprintln!("hersir: a desktop notification couldn't be shown: {e}");
            return;
        }
    };
    if WAITING.fetch_add(1, Ordering::SeqCst) < MAX_WAITING {
        handle.wait_for_action(|action| {
            if action == "default" {
                open(app, &n.route);
            }
        });
    }
    WAITING.fetch_sub(1, Ordering::SeqCst);
}

/// Windows: a toast from Gizai (its AppUserModelID, `APP_ID`, which install.ps1's Start menu shortcut carries; without
/// that shortcut, as in a dev build, Windows shows no toast). A click on it while it shows opens the window on the card
/// or the chat; this thread waits for that until the toast goes (it times out into the notification centre, or is
/// dismissed). Gizai doesn't hear a click in the notification centre later.
#[cfg(windows)]
fn show_now(app: &AppHandle, n: Notice) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static WAITING: AtomicUsize = AtomicUsize::new(0);
    let mut note = notify_rust::Notification::new();
    note.app_id(crate::APP_ID).summary(&n.title).body(&n.body);
    let handle = match note.show() {
        Ok(h) => h,
        Err(e) => {
            eprintln!("hersir: a desktop notification couldn't be shown: {e}");
            return;
        }
    };
    if WAITING.fetch_add(1, Ordering::SeqCst) < MAX_WAITING {
        // a click on the toast itself (not a button: it has none) is the default response
        let _ = handle.wait_for_response(|r: &notify_rust::NotificationResponse| {
            if matches!(r, notify_rust::NotificationResponse::Default) {
                open(app, &n.route);
            }
        });
    }
    WAITING.fetch_sub(1, Ordering::SeqCst);
}

/// macOS: the notification only informs (a click shows nothing more): the tray's Open Gizai and the Dock icon bring the
/// window back. It comes from Gizai (`APP_ID`, Hersir.app's bundle id) when macOS knows Hersir.app, else from notify-rust's
/// stand-in, Finder. Whether it shows is up to System Settings → Notifications.
#[cfg(target_os = "macos")]
fn show_now(_app: &AppHandle, n: Notice) {
    static APP: std::sync::Once = std::sync::Once::new();
    APP.call_once(|| {
        let _ = notify_rust::set_application(crate::APP_ID);
    });
    let mut note = notify_rust::Notification::new();
    note.appname("Hersir").summary(&n.title).body(&n.body);
    if let Err(e) = note.show() {
        eprintln!("hersir: a desktop notification couldn't be shown: {e}");
    }
}

/// The text under the first line, safe for a notification server that reads markup there (most do, mako too): `&`, `<`
/// and `>` show as written.
#[cfg(all(unix, not(target_os = "macos")))]
fn body_text(text: &str) -> String {
    static MARKUP: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let markup = *MARKUP.get_or_init(|| notify_rust::get_capabilities().is_ok_and(|c| c.iter().any(|c| c == "body-markup")));
    if !markup {
        return text.to_string();
    }
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

