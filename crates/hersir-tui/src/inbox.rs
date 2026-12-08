//! What needs you, as the window's Inbox has it: `src/lib/inbox.ts` ported, rule for rule (its tests are the check), and
//! the Inbox's sections in the window's order (`TasksPage` with `inboxFor`): the chats that wait for you (newest first),
//! Run this for me (the cards whose agent asks you to run commands, last updated first), then the other cards that need
//! you, last updated first, grouped by column in board order. The status bar's "need you" is `inbox_count`.
use crate::model::ChatThread;
use gizai_core::model::Task;

/// What the Inbox reads of a card (inbox.ts's `Card`): `Task` has it, and so does the small `Card` below.
pub trait InboxCard {
    fn hold(&self) -> Option<&str>;
    fn state_category(&self) -> &str;
    fn assignee_id(&self) -> Option<&str>;
    fn run_for_me(&self) -> &[String];
    fn with_lead(&self) -> bool;
}

impl InboxCard for Task {
    fn hold(&self) -> Option<&str> {
        self.hold.as_deref()
    }
    fn state_category(&self) -> &str {
        &self.state_category
    }
    fn assignee_id(&self) -> Option<&str> {
        self.assignee_id.as_deref()
    }
    fn run_for_me(&self) -> &[String] {
        &self.run_for_me
    }
    fn with_lead(&self) -> bool {
        self.with_lead
    }
}

/// A card with only what the Inbox reads (inbox.ts's `Card`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Card {
    pub hold: Option<String>,
    pub state_category: String,
    pub assignee_id: Option<String>,
    pub run_for_me: Vec<String>,
    pub with_lead: bool,
}

impl InboxCard for Card {
    fn hold(&self) -> Option<&str> {
        self.hold.as_deref()
    }
    fn state_category(&self) -> &str {
        &self.state_category
    }
    fn assignee_id(&self) -> Option<&str> {
        self.assignee_id.as_deref()
    }
    fn run_for_me(&self) -> &[String] {
        &self.run_for_me
    }
    fn with_lead(&self) -> bool {
        self.with_lead
    }
}

/// `hasPending`: calls of the Chief's wait for your approval in the chat.
pub fn has_pending(t: &ChatThread) -> bool {
    t.pending_actions > 0
}

/// `chatWaits`: a chat the Chief started that you haven't answered or dismissed, or one with calls of the Chief's that
/// wait for your approval, whoever started it.
pub fn chat_waits(t: &ChatThread) -> bool {
    (t.kind.as_deref().is_some_and(|k| !k.is_empty()) && t.waiting) || has_pending(t)
}

/// `waitingChats`: the chats that wait for you, newest first; they head the Inbox.
pub fn waiting_chats(threads: &[ChatThread]) -> Vec<&ChatThread> {
    let mut out: Vec<&ChatThread> = threads.iter().filter(|t| chat_waits(t)).collect();
    out.sort_by_key(|t| std::cmp::Reverse(t.updated_at));
    out
}

/// `inboxCount`: the cards that need you and the chats that wait for you.
pub fn inbox_count<C: InboxCard>(tasks: &[C], threads: &[ChatThread], you_id: &str) -> usize {
    tasks.iter().filter(|t| needs_you(*t, you_id)).count() + waiting_chats(threads).len()
}

/// `chatLabel`: "Approval" while calls of the Chief's wait for your approval in the chat; else "Question" or "Approval"
/// while a chat the Chief started waits for you, "Chief" after; nothing for your own chats.
pub fn chat_label(t: &ChatThread) -> Option<&'static str> {
    if has_pending(t) {
        return Some("Approval");
    }
    if !t.kind.as_deref().is_some_and(|k| !k.is_empty()) {
        return None;
    }
    if !t.waiting {
        return Some("Chief");
    }
    Some(if t.kind.as_deref() == Some("approval") { "Approval" } else { "Question" })
}

/// `chatLabelTitle`: what the label means, in words.
pub fn chat_label_title(t: &ChatThread) -> String {
    match t.pending_actions {
        n if n > 1 => format!("{n} calls of the Chief's wait for your approval here"),
        1 => "A call of the Chief's waits for your approval here".into(),
        _ if t.waiting => "The Chief asks you this".into(),
        _ => "The Chief started this chat".into(),
    }
}

/// `needsYou`: an open card on hold (an agent or a gate needs a person), except one whose question is with the Chief, or
/// one waiting for you in Review or Deploy. The same rule as gizai-core's `tasks::needs_you`.
pub fn needs_you<C: InboxCard + ?Sized>(t: &C, you_id: &str) -> bool {
    let cat = t.state_category();
    if cat == "done" || cat == "cancelled" {
        return false;
    }
    (t.hold().is_some() && !t.with_lead()) || ((cat == "review" || cat == "deploy") && t.assignee_id() == Some(you_id))
}

/// `asksToRun`: Run this for me, an open card on hold whose agent asks you to run commands it may not run. The Inbox
/// shows these on top, each with its commands, instead of in the list.
pub fn asks_to_run<C: InboxCard + ?Sized>(t: &C) -> bool {
    needs_you(t, "") && t.hold().is_some() && !t.run_for_me().is_empty()
}

/// A board column, for the Inbox's groups: its id and its name (with more than one team, "In progress · Software").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    pub id: String,
    pub name: String,
}

/// The Inbox, in the window's order.
#[derive(Debug, Clone, Default)]
pub struct Sections<'a> {
    /// The chats that wait for you, newest first.
    pub chats: Vec<&'a ChatThread>,
    /// Run this for me, last updated first.
    pub asks: Vec<&'a Task>,
    /// The other cards that need you: a group per column in board order (a column the boards don't have first, by the
    /// card's own column name), each last updated first.
    pub groups: Vec<(String, Vec<&'a Task>)>,
}

impl Sections<'_> {
    /// The Inbox's count: what it lists. The same as `inbox_count` for the cards on the board.
    pub fn count(&self) -> usize {
        self.chats.len() + self.asks.len() + self.groups.iter().map(|(_, g)| g.len()).sum::<usize>()
    }
}

/// The Inbox's sections from every open card and every chat, as the window's Inbox lists them; `columns` in board order
/// (every team's, in team order).
pub fn sections<'a>(tasks: &'a [Task], threads: &'a [ChatThread], you_id: &str, columns: &[Column]) -> Sections<'a> {
    let open: Vec<&Task> = tasks.iter().filter(|t| t.archived_at.is_none()).collect();
    let mut asks: Vec<&Task> = open.iter().copied().filter(|t| asks_to_run(*t)).collect();
    asks.sort_by_key(|t| std::cmp::Reverse(t.updated_at));
    let mut cards: Vec<&Task> = open.iter().copied().filter(|t| needs_you(*t, you_id) && !asks_to_run(*t)).collect();
    cards.sort_by_key(|t| std::cmp::Reverse(t.updated_at));
    // groupTasks by "status": the groups in the order their first card comes, then sorted by the column's place (one the
    // boards don't have, -1, first)
    let mut groups: Vec<(String, String, Vec<&Task>)> = Vec::new();
    for t in cards {
        match groups.iter_mut().find(|(id, _, _)| *id == t.state_id) {
            Some(g) => g.2.push(t),
            None => {
                let name = columns.iter().find(|c| c.id == t.state_id).map(|c| c.name.clone()).unwrap_or_else(|| t.state_name.clone());
                groups.push((t.state_id.clone(), name, vec![t]));
            }
        }
    }
    let place = |id: &str| columns.iter().position(|c| c.id == id).map(|i| i as i64).unwrap_or(-1);
    groups.sort_by_key(|(id, _, _)| place(id));
    Sections { chats: waiting_chats(threads), asks, groups: groups.into_iter().map(|(_, name, g)| (name, g)).collect() }
}
