//! The Inbox (GA-410): the window's Inbox in the terminal, in its order and with its count, live; the calls that wait for
//! your Approve with Approve, Discard and Approve all; the Chief's chats that wait, answered in the box or in `$EDITOR`,
//! and ×; Clear hold and OK; Enter on a card or a chat; `i` from every view; the layout at 160, 120, 80 and 60 columns.
use crate::fake::FakeHersir;
use crate::live::{SECOND, pump_until, screen};
use crate::support::{NOW, Screen, demo_json, no_color, snapshot};
use hersir_tui::demo::DemoSource;
use hersir_tui::editor;
use hersir_tui::inbox::{self, Card, Column};
use hersir_tui::model::ChatThread;
use hersir_tui::source::{Answer, Connection, Source, SourceError};
use hersir_tui::views::VIEWS;
use gizai_core::model::Task;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

/// The widths the card names, with a height each.
const SIZES: &[(u16, u16)] = &[(160, 30), (120, 30), (80, 24), (60, 24)];

const TERMINAL: &str = "demo-chat-terminal";
const QUESTION: &str = "demo-chat-question";
const MOVE: &str = "demo-call-move";
const NOTE: &str = "demo-call-note";

// ---- the source: the demo data, every call recorded, some answers set by the test ----

/// What a test set: a command's answer (for one chat only when `thread` is set), or Hersir's refusal.
type Set = (String, Option<String>, Result<Value, String>);

#[derive(Clone, Default)]
pub struct Recorded {
    pub calls: Arc<Mutex<Vec<(String, Value)>>>,
    set: Arc<Mutex<Vec<Set>>>,
}

pub struct RecordingSource {
    demo: DemoSource,
    rec: Recorded,
}

impl Source for RecordingSource {
    fn call(&self, cmd: &str, args: Value) -> Answer<Value> {
        self.rec.calls.lock().unwrap().push((cmd.to_string(), args.clone()));
        let thread = args.get("threadId").and_then(Value::as_str);
        let set = self.rec.set.lock().unwrap().iter().rev()
            .find(|(c, t, _)| c == cmd && (t.is_none() || t.as_deref() == thread))
            .map(|(_, _, a)| a.clone());
        match set {
            Some(Ok(v)) => Ok(v),
            Some(Err(e)) => Err(SourceError(e)),
            None => self.demo.call(cmd, args),
        }
    }

    fn connection(&self) -> Connection {
        Connection { text: "Test data".into(), problem: false }
    }
}

impl Recorded {
    /// The arguments of each call of `cmd`, in order.
    pub fn of(&self, cmd: &str) -> Vec<Value> {
        self.calls.lock().unwrap().iter().filter(|(c, _)| c == cmd).map(|(_, a)| a.clone()).collect()
    }

    /// The writes, by command, in order.
    pub fn writes(&self) -> Vec<String> {
        const WRITES: &[&str] =
            &["approve_pending_action", "approve_pending_actions", "discard_pending_action", "send_chat", "dismiss_chat", "update_task"];
        self.calls.lock().unwrap().iter().filter(|(c, _)| WRITES.contains(&c.as_str())).map(|(c, _)| c.clone()).collect()
    }

    pub fn answer(&self, cmd: &str, v: Value) {
        self.set.lock().unwrap().push((cmd.into(), None, Ok(v)));
    }

    pub fn answer_for(&self, cmd: &str, thread: &str, v: Value) {
        self.set.lock().unwrap().push((cmd.into(), Some(thread.into()), Ok(v)));
    }

    pub fn refuse(&self, cmd: &str, sentence: &str) {
        self.set.lock().unwrap().push((cmd.into(), None, Err(sentence.into())));
    }
}

/// hersir-tui on the demo data with every call recorded; `setup` may set answers before the first load.
pub fn recorded_with(w: u16, h: u16, setup: impl FnOnce(&Recorded)) -> (Screen, Recorded) {
    let rec = Recorded::default();
    setup(&rec);
    let s = Screen::with(Box::new(RecordingSource { demo: DemoSource::at(NOW), rec: rec.clone() }), no_color(), w, h);
    (s, rec)
}

/// The Inbox open (`i`), drawn at the demo's now.
fn inbox_with(w: u16, h: u16, setup: impl FnOnce(&Recorded)) -> (Screen, Recorded) {
    let (mut s, rec) = recorded_with(w, h, setup);
    s.keys("i");
    redraw(&mut s);
    assert_eq!(s.view(), "inbox");
    (s, rec)
}

fn inbox(w: u16, h: u16) -> (Screen, Recorded) {
    inbox_with(w, h, |_| {})
}

/// Draws again at the demo's now (a write loads the data again, which sets the clock's now).
fn redraw(s: &mut Screen) {
    s.app.data.now = NOW;
    s.draw();
}

/// The bottom line of the focused pane: the selected item's keys.
fn hint(s: &Screen) -> String {
    let a = s.app.areas[s.app.focus];
    s.row(a.y + a.height - 1).chars().skip(a.x as usize).take(a.width as usize).collect::<String>().trim().to_string()
}

/// The focused pane's rows, each from its own left edge.
fn pane(s: &Screen) -> Vec<String> {
    let a = s.app.areas[s.app.focus];
    (a.y..a.y + a.height).map(|y| s.row(y).chars().skip(a.x as usize).take(a.width as usize).collect::<String>().trim_end().to_string()).collect()
}

/// Whether the focused pane says `text`, its words read across the lines it wraps over.
#[track_caller]
fn says(s: &Screen, text: &str) {
    let words = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
    let rows = pane(s);
    assert!(words(&rows.join(" ")).contains(&words(text)), "{text:?} should show:\n{}", s.text());
}

/// The status bar's count.
fn need_you(s: &Screen) -> usize {
    let bar = s.row(s.height() - 1);
    let at = bar.find("◆ ").unwrap_or_else(|| panic!("the count in {bar:?}"));
    bar[at + "◆ ".len()..].split_whitespace().next().unwrap().parse().unwrap()
}

/// The Inbox's header count.
fn header_count(s: &Screen) -> usize {
    let head = &pane(s)[0];
    head.trim().strip_prefix("Inbox ").unwrap_or_else(|| panic!("the Inbox's header: {head:?}")).split_whitespace().next().unwrap().parse().unwrap()
}

/// Selects the item `n` (0: the first), from the top.
fn select(s: &mut Screen, n: usize) {
    s.keys("g");
    for _ in 0..n {
        s.keys("j");
    }
}

// ---- inbox.ts, ported: its tests (src/lib/inbox.test.ts, src/lib/inboxPending.test.ts) against crate::inbox ----

/// inbox.test.ts's `t`: an open card with no hold, in "ready".
fn t(hold: Option<&str>, cat: &str, assignee: Option<&str>) -> Card {
    Card { hold: hold.map(str::to_string), state_category: cat.into(), assignee_id: assignee.map(str::to_string), ..Card::default() }
}

fn chat(id: &str, kind: Option<&str>, waiting: bool, updated_at: i64, pending: i64) -> ChatThread {
    ChatThread { id: id.into(), kind: kind.map(str::to_string), waiting, updated_at, pending_actions: pending, ..ChatThread::default() }
}

#[test]
fn inbox_ts_needs_you_counts_cards_on_hold_and_cards_waiting_in_review_for_you() {
    assert!(inbox::needs_you(&t(Some("needs_decision"), "ready", None), "me"));
    assert!(inbox::needs_you(&t(None, "review", Some("me")), "me"));
    // skips Review cards for someone else and ordinary cards
    assert!(!inbox::needs_you(&t(None, "review", Some("sanne")), "me"));
    assert!(!inbox::needs_you(&t(None, "in_progress", Some("me")), "me"));
    assert!(!inbox::needs_you(&t(Some("blocked"), "done", None), "me"));
    // Deploy on you too, and nothing cancelled
    assert!(inbox::needs_you(&t(None, "deploy", Some("me")), "me"));
    assert!(!inbox::needs_you(&t(Some("blocked"), "cancelled", None), "me"));
}

#[test]
fn inbox_ts_lists_only_the_chiefs_chats_that_still_wait_newest_first() {
    let threads = [
        chat("mine", None, false, 9, 0),
        chat("old", Some("question"), true, 1, 0),
        chat("answered", Some("approval"), false, 8, 0),
        chat("new", Some("approval"), true, 5, 0),
    ];
    let ids: Vec<&str> = inbox::waiting_chats(&threads).iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["new", "old"]);
}

#[test]
fn inbox_ts_counts_the_cards_that_need_you_and_the_waiting_chats() {
    let cards = [t(Some("needs_decision"), "ready", None), t(None, "in_progress", None)];
    let threads = [chat("c", Some("question"), true, 0, 0), chat("c", Some("approval"), false, 0, 0), chat("c", None, false, 0, 0)];
    assert_eq!(inbox::inbox_count(&cards, &threads, "me"), 2);
    assert_eq!(inbox::inbox_count::<Card>(&[], &threads, "me"), 1);
    assert_eq!(inbox::inbox_count::<Card>(&[], &[], "me"), 0);
}

#[test]
fn inbox_ts_chat_label_says_question_or_approval_while_it_waits_chief_after_nothing_for_your_own() {
    assert_eq!(inbox::chat_label(&chat("c", Some("question"), true, 0, 0)), Some("Question"));
    assert_eq!(inbox::chat_label(&chat("c", Some("approval"), true, 0, 0)), Some("Approval"));
    assert_eq!(inbox::chat_label(&chat("c", Some("approval"), false, 0, 0)), Some("Chief"));
    assert_eq!(inbox::chat_label(&chat("c", Some("question"), false, 0, 0)), Some("Chief"));
    assert_eq!(inbox::chat_label(&chat("c", None, false, 0, 0)), None);
}

#[test]
fn inbox_ts_asks_to_run_is_an_open_card_on_any_hold_whose_agent_asks_you_to_run_commands() {
    let cmds = vec!["sudo pacman -S libayatana-appindicator".to_string()];
    let with = |c: Card, run: &Vec<String>| Card { run_for_me: run.clone(), ..c };
    assert!(inbox::asks_to_run(&with(t(Some("needs_decision"), "ready", None), &cmds)));
    assert!(inbox::asks_to_run(&with(t(Some("blocked"), "ready", None), &cmds)));
    assert!(inbox::asks_to_run(&with(t(Some("needs_decision"), "testing", None), &cmds)));
    // not without a hold, without commands, or for a card that is done or cancelled
    assert!(!inbox::asks_to_run(&with(t(None, "ready", None), &cmds)));
    assert!(!inbox::asks_to_run(&with(t(Some("needs_decision"), "ready", None), &vec![])));
    assert!(!inbox::asks_to_run(&t(Some("needs_decision"), "ready", None)));
    assert!(!inbox::asks_to_run(&with(t(Some("blocked"), "done", None), &cmds)));
    assert!(!inbox::asks_to_run(&with(t(Some("blocked"), "cancelled", None), &cmds)));
    // counts once in the Inbox's count, like any held card
    assert_eq!(inbox::inbox_count(&[with(t(Some("needs_decision"), "ready", None), &cmds), t(Some("needs_decision"), "ready", None)], &[], "me"), 2);
}

#[test]
fn inbox_ts_needs_you_leaves_out_a_held_card_whose_question_is_with_the_chief() {
    let card = |hold: Option<&str>, with_lead: bool, cat: &str, assignee: Option<&str>| Card { with_lead, ..t(hold, cat, assignee) };
    assert!(!inbox::needs_you(&card(Some("needs_decision"), true, "ready", None), "me"));
    assert!(inbox::needs_you(&card(Some("needs_decision"), false, "ready", None), "me"));
    assert!(inbox::needs_you(&t(Some("needs_decision"), "ready", None), "me"));
    // still counts a Review card for you, and the count follows
    assert!(inbox::needs_you(&card(Some("needs_decision"), true, "review", Some("me")), "me"));
    let cards = [card(Some("needs_decision"), true, "ready", None), t(Some("needs_decision"), "ready", None), t(Some("blocked"), "ready", None)];
    assert_eq!(inbox::inbox_count(&cards, &[], "me"), 2);
}

/// The same rule in gizai-core: `tasks::needs_you` leaves out what `needs_you` leaves out (inbox.test.ts's GA-70 check).
#[test]
fn inbox_ts_needs_you_and_gizai_cores_tasks_needs_you_leave_out_a_card_with_the_chief() {
    let rust_tasks = include_str!("../../../gizai-core/src/tasks.rs");
    let at = rust_tasks.find("pub fn needs_you").expect("tasks::needs_you");
    let f = &rust_tasks[at..(at + 800).min(rust_tasks.len())];
    assert!(f.contains("(t.hold IS NOT NULL AND COALESCE({WITH_LEAD}, 0) = 0)"), "{f}");
    assert!(f.contains("(s.category IN ('review','deploy') AND t.assignee_actor_id = ?1)"), "{f}");
    // and the window's inbox.ts still has the rules ported here
    let ts = include_str!("../../../../src/lib/inbox.ts");
    assert!(ts.contains("return (!!t.hold && !t.withLead) || ((t.stateCategory === \"review\" || t.stateCategory === \"deploy\") && t.assigneeId === youId);"));
    assert!(ts.contains("return (!!t.kind && !!t.waiting) || hasPending(t);"));
    assert!(ts.contains("return needsYou(t, \"\") && !!t.hold && (t.runForMe?.length ?? 0) > 0;"));
}

#[test]
fn inbox_ts_chats_with_calls_that_wait_wait_for_you_your_own_too() {
    assert!(inbox::has_pending(&chat("c", None, false, 0, 1)));
    assert!(!inbox::has_pending(&chat("c", None, false, 0, 0)));
    assert!(inbox::chat_waits(&chat("c", None, false, 0, 2)));
    assert!(inbox::chat_waits(&chat("c", Some("approval"), false, 0, 1)));
    assert!(!inbox::chat_waits(&chat("c", None, false, 0, 0)));
    assert!(inbox::chat_waits(&chat("c", Some("question"), true, 0, 0)));
    assert!(!inbox::chat_waits(&chat("c", Some("question"), false, 0, 0)));
}

#[test]
fn inbox_ts_chats_with_calls_head_the_inbox_with_the_chiefs_questions_newest_first_each_once() {
    let threads = [
        chat("mine", None, false, 9, 0),
        chat("mine-pending", None, false, 4, 1),
        chat("question", Some("question"), true, 6, 0),
        chat("both", Some("approval"), true, 8, 3),
        chat("answered-pending", Some("question"), false, 2, 1),
        chat("answered", Some("approval"), false, 7, 0),
    ];
    let ids: Vec<&str> = inbox::waiting_chats(&threads).iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["both", "question", "mine-pending", "answered-pending"]);
    assert_eq!(inbox::inbox_count(&[t(Some("blocked"), "ready", None)], &threads, "you"), 5);
}

#[test]
fn inbox_ts_chats_with_calls_are_labelled_approval_and_the_label_says_how_many_wait() {
    assert_eq!(inbox::chat_label(&chat("c", None, false, 0, 1)), Some("Approval"));
    assert_eq!(inbox::chat_label(&chat("c", Some("question"), true, 0, 1)), Some("Approval"));
    assert_eq!(inbox::chat_label(&chat("c", Some("question"), true, 0, 0)), Some("Question"));
    assert_eq!(inbox::chat_label(&chat("c", Some("question"), false, 0, 0)), Some("Chief"));
    assert_eq!(inbox::chat_label(&chat("c", None, false, 0, 0)), None);
    assert_eq!(inbox::chat_label_title(&chat("c", None, false, 0, 1)), "A call of the Chief's waits for your approval here");
    assert_eq!(inbox::chat_label_title(&chat("c", None, false, 0, 3)), "3 calls of the Chief's wait for your approval here");
    assert_eq!(inbox::chat_label_title(&chat("c", Some("question"), true, 0, 0)), "The Chief asks you this");
    assert_eq!(inbox::chat_label_title(&chat("c", Some("question"), false, 0, 0)), "The Chief started this chat");
}

// ---- the Inbox's order, as the window's TasksPage makes it ----

/// The window's Inbox (`TasksPage` with `inboxFor`), written again here from src/pages/TasksPage.tsx and
/// src/lib/taskView.ts on the commands' answers: "From the Chief n", each waiting chat (newest first), "Run this for me n"
/// with its cards (last updated first), then the other cards that need you by column ("name · team" with more than one
/// team) in board order (a column the boards don't have first), each last updated first.
fn window_inbox(tasks: &Value, chats: &Value, you: &str, boards: &[Value]) -> Vec<String> {
    let several = boards.len() > 1;
    let mut states: Vec<(String, String)> = Vec::new();
    for b in boards {
        let mut st: Vec<&Value> = b["states"].as_array().unwrap().iter().collect();
        st.sort_by(|a, c| a["sortKey"].as_str().cmp(&c["sortKey"].as_str()));
        for s in st {
            let name = s["name"].as_str().unwrap();
            let name = if several { format!("{name} · {}", b["name"].as_str().unwrap()) } else { name.to_string() };
            states.push((s["id"].as_str().unwrap().to_string(), name));
        }
    }
    let truthy = |v: &Value| match v {
        Value::Null => false,
        Value::String(s) => !s.is_empty(),
        Value::Bool(b) => *b,
        _ => true,
    };
    let needs_you = |t: &Value, you: &str| {
        let cat = t["stateCategory"].as_str().unwrap();
        if cat == "done" || cat == "cancelled" {
            return false;
        }
        (truthy(&t["hold"]) && !truthy(&t["withLead"])) || ((cat == "review" || cat == "deploy") && t["assigneeId"].as_str() == Some(you))
    };
    let asks = |t: &Value| needs_you(t, "") && truthy(&t["hold"]) && t["runForMe"].as_array().is_some_and(|a| !a.is_empty());
    let by_updated = |list: &mut Vec<&Value>| list.sort_by(|a, b| b["updatedAt"].as_i64().cmp(&a["updatedAt"].as_i64()));
    let mut out = Vec::new();
    let mut waiting: Vec<&Value> = chats.as_array().unwrap().iter()
        .filter(|c| (truthy(&c["kind"]) && truthy(&c["waiting"])) || c["pendingActions"].as_i64().unwrap_or(0) > 0)
        .collect();
    by_updated(&mut waiting);
    if !waiting.is_empty() {
        out.push(format!("From the Chief {}", waiting.len()));
        out.extend(waiting.iter().map(|c| format!("chat {}", c["title"].as_str().unwrap())));
    }
    let open: Vec<&Value> = tasks.as_array().unwrap().iter().filter(|t| t["archivedAt"].is_null()).collect();
    let mut asked: Vec<&Value> = open.iter().copied().filter(|t| asks(t)).collect();
    by_updated(&mut asked);
    if !asked.is_empty() {
        out.push(format!("Run this for me {}", asked.len()));
        out.extend(asked.iter().map(|t| format!("card {}", t["identifier"].as_str().unwrap())));
    }
    let mut shown: Vec<&Value> = open.iter().copied().filter(|t| needs_you(t, you) && !asks(t)).collect();
    by_updated(&mut shown);
    let mut groups: Vec<(String, String, Vec<&Value>)> = Vec::new();
    for t in shown {
        let id = t["stateId"].as_str().unwrap().to_string();
        match groups.iter_mut().find(|g| g.0 == id) {
            Some(g) => g.2.push(t),
            None => {
                let label = states.iter().find(|s| s.0 == id).map(|s| s.1.clone()).unwrap_or_else(|| t["stateName"].as_str().unwrap().to_string());
                groups.push((id, label, vec![t]));
            }
        }
    }
    let order = |id: &str| states.iter().position(|s| s.0 == id).map(|i| i as i64).unwrap_or(-1);
    groups.sort_by_key(|g| order(&g.0));
    for (_, label, cards) in groups {
        out.push(format!("{label} {}", cards.len()));
        out.extend(cards.iter().map(|t| format!("card {}", t["identifier"].as_str().unwrap())));
    }
    out
}

/// What the Inbox shows, read off the whole list (drawn on a screen tall enough): its headings, and each chat (by its
/// title) and card (by its id), in order.
fn shown_inbox(s: &mut Screen, chats: &Value) -> Vec<String> {
    let (w, h) = (s.width(), s.height());
    s.resize(w, 400);
    redraw(s);
    let rows = pane(s);
    s.resize(w, h);
    redraw(s);
    let titles: Vec<&str> = chats.as_array().unwrap().iter().map(|c| c["title"].as_str().unwrap()).collect();
    let mut out = Vec::new();
    // the header, then the list; the last row is the selected item's keys
    let last = rows.iter().rposition(|r| !r.trim().is_empty()).unwrap();
    for row in &rows[1..last] {
        let Some(line) = row.strip_prefix(' ') else { continue };
        if line.is_empty() || line.starts_with(' ') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("◆ ").or_else(|| line.strip_prefix("● ")) {
            if let Some(title) = ["Approval  ", "Question  ", "Chief  "].iter().find_map(|l| rest.strip_prefix(l)) {
                let t = titles.iter().find(|t| title.starts_with(**t)).unwrap_or_else(|| panic!("a chat's title in {line:?}"));
                out.push(format!("chat {t}"));
            } else {
                out.push(format!("card {}", rest.split_whitespace().next().unwrap()));
            }
        } else {
            out.push(line.to_string());
        }
    }
    out
}

fn boards() -> Vec<Value> {
    let teams = demo_json("list_teams");
    let by_id = demo_json("get_team");
    teams.as_array().unwrap().iter().map(|t| by_id["$answers"][t["id"].as_str().unwrap()].clone()).collect()
}

#[test]
fn the_inbox_lists_the_windows_items_in_its_order_and_counts_as_the_status_bar() {
    let (mut s, _) = inbox(1200, 40);
    let tasks = demo_json("list_tasks");
    let chats = demo_json("list_chat_threads");
    let you = demo_json("you_id");
    let want = window_inbox(&tasks, &chats, you.as_str().unwrap(), &boards());
    assert_eq!(shown_inbox(&mut s, &chats), want);
    // the hand-over's order: the terminal's chat, the question; KADE-5; To do (GFW-6, GFW-5), Review, Deploy
    assert_eq!(want, [
        "From the Chief 2",
        "chat Chief in the terminal, 7 Dec 14:02",
        "chat GFW-5: a wishlist in the browser, or after signing in?",
        "Run this for me 1",
        "card KADE-5",
        "To do · My team 2",
        "card GFW-6",
        "card GFW-5",
        "Review · My team 2",
        "card GFW-2",
        "card KADE-3",
        "Deploy · My team 1",
        "card GFW-8",
    ]);
    // its count: what it lists, the status bar's, and the window's inboxCount (the badge)
    let listed = want.iter().filter(|l| l.starts_with("chat ") || l.starts_with("card ")).count();
    assert_eq!(header_count(&s), 8);
    assert_eq!(header_count(&s), listed);
    assert_eq!(need_you(&s), listed);
    assert_eq!(s.app.data.needs_count(), listed);
}

/// The window's order on other data: a column the boards don't have comes first under the card's own column name, each
/// group last updated first, a card with the Chief and an archived card left out, one team without "· team".
#[test]
fn the_inbox_follows_the_windows_order_on_other_data() {
    let mut tasks = demo_json("list_tasks");
    for t in tasks.as_array_mut().unwrap() {
        match t["identifier"].as_str().unwrap() {
            "KADE-4" => {
                t["stateId"] = json!("a-column-no-board-has");
                t["stateName"] = json!("Elsewhere");
                t["hold"] = json!("blocked");
            }
            "GFW-5" => t["updatedAt"] = json!(1),
            "GFW-6" => t["withLead"] = json!(true),
            "GFW-2" => t["archivedAt"] = json!(NOW),
            "GFW-9" => {
                t["hold"] = json!("needs_decision");
                t["updatedAt"] = json!(NOW);
            }
            "KADE-3" => t["stateCategory"] = json!("deploy"),
            _ => {}
        }
    }
    let chats = json!([
        {"id": "a", "title": "Oldest question", "kind": "question", "waiting": true, "updatedAt": 10, "pendingActions": 0},
        {"id": "b", "title": "Your own, calls wait", "kind": null, "waiting": false, "updatedAt": 30, "pendingActions": 1},
        {"id": "c", "title": "Answered", "kind": "approval", "waiting": false, "updatedAt": 40, "pendingActions": 0},
        {"id": "d", "title": "Newest approval", "kind": "approval", "waiting": true, "updatedAt": 50, "pendingActions": 0}
    ]);
    let my_team = demo_json("get_team")["$answers"]["null"].clone();
    let (tasks2, chats2, team2) = (tasks.clone(), chats.clone(), my_team.clone());
    let (mut s, _) = inbox_with(1200, 40, move |rec| {
        rec.answer("list_tasks", tasks2);
        rec.answer("list_chat_threads", chats2);
        rec.answer("list_teams", json!([{"id": team2["id"], "name": team2["name"]}]));
        rec.answer("get_team", team2);
        rec.answer("pending_actions", json!([]));
    });
    let want = window_inbox(&tasks, &chats, demo_json("you_id").as_str().unwrap(), &[my_team]);
    assert_eq!(shown_inbox(&mut s, &chats), want);
    assert_eq!(want[..3], ["From the Chief 3", "chat Newest approval", "chat Your own, calls wait"]);
    assert!(want.contains(&"Elsewhere 1".to_string()) && want.iter().position(|l| l == "Elsewhere 1") < want.iter().position(|l| l.starts_with("To do")), "{want:?}");
    assert!(!want.iter().any(|l| l.contains("GFW-6") || l.contains("GFW-2") || l.contains("· My team")), "{want:?}");
    assert_eq!(header_count(&s), need_you(&s));
}

/// inbox::sections on its own: the groups in board order, an unknown column first by its own name, last updated first.
#[test]
fn sections_group_the_cards_by_column_in_board_order() {
    let mut raw = demo_json("list_tasks");
    for t in raw.as_array_mut().unwrap() {
        if t["identifier"] == "KADE-4" {
            t["stateId"] = json!("gone");
            t["stateName"] = json!("Gone");
            t["hold"] = json!("blocked");
        }
    }
    let tasks: Vec<Task> = serde_json::from_value(raw).unwrap();
    let chats: Vec<ChatThread> = serde_json::from_value(demo_json("list_chat_threads")).unwrap();
    let team = &boards()[0];
    let mut states: Vec<&Value> = team["states"].as_array().unwrap().iter().collect();
    states.sort_by(|a, b| a["sortKey"].as_str().cmp(&b["sortKey"].as_str()));
    let columns: Vec<Column> = states.iter().map(|s| Column { id: s["id"].as_str().unwrap().into(), name: s["name"].as_str().unwrap().into() }).collect();
    let you = demo_json("you_id");
    let s = inbox::sections(&tasks, &chats, you.as_str().unwrap(), &columns);
    let names: Vec<&str> = s.groups.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["Gone", "To do", "Review", "Deploy"]);
    for (_, g) in &s.groups {
        assert!(g.windows(2).all(|w| w[0].updated_at >= w[1].updated_at), "last updated first");
    }
    let to_do: Vec<&str> = s.groups[1].1.iter().map(|t| t.identifier.as_str()).collect();
    assert_eq!(to_do, ["GFW-6", "GFW-5"]);
    assert_eq!(s.asks.iter().map(|t| t.identifier.as_str()).collect::<Vec<_>>(), ["KADE-5"]);
    assert_eq!(s.chats.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), [TERMINAL, QUESTION]);
    assert_eq!(s.count(), inbox::inbox_count(&tasks, &chats, you.as_str().unwrap()));
}

// ---- i: the Inbox from every view ----

#[test]
fn i_opens_the_inbox_from_every_view_in_the_boards_pane() {
    // from the board
    let mut s = Screen::new(160, 30);
    s.keys("i");
    assert_eq!(s.view(), "inbox");
    assert_eq!(s.app.focus, 1, "in the board's pane");
    assert_eq!(s.app.panes[1].stack.len(), 2, "over the board");
    s.keys("Esc");
    assert_eq!(s.view(), "board");
    // from a card: the Inbox over it; Esc back to the card
    s.keys("l l j Enter");
    assert_eq!(s.view(), "card");
    s.keys("i");
    assert_eq!(s.view(), "inbox");
    s.keys("Esc");
    assert_eq!(s.view(), "card");
    s.keys("Esc");
    // from the focused Chief pane, its session open, i is its CLI's (GA-413); >inbox at a message's start opens the
    // Inbox in the board's pane, focused
    s.keys("Tab");
    assert_eq!(s.app.focus, 0);
    s.keys("i");
    assert_eq!((s.app.focus, s.view()), (0, "chief"), "i in the Chief's pane goes to its CLI");
    s.keys("Enter >").typed("inbox").keys("Enter");
    assert_eq!(s.app.focus, 1);
    assert_eq!(s.view(), "inbox");
    // a card opened from the Inbox; i brings the Inbox under it back, not a second one
    s.keys("End Enter");
    assert_eq!(s.view(), "card");
    let depth = s.app.panes[1].stack.len();
    s.keys("i");
    assert_eq!(s.view(), "inbox");
    assert_eq!(s.app.panes[1].stack.len(), depth - 1);
    assert_eq!(s.app.panes[1].stack.iter().filter(|v| v.info().name == "inbox").count(), 1);
    // under 120 columns too (from the Chief's pane: >inbox)
    let mut s = Screen::new(80, 24);
    s.keys("Tab >").typed("inbox").keys("Enter");
    assert_eq!(s.view(), "inbox");
    s.assert_shows("Inbox 8");
}

#[test]
fn i_is_a_letter_while_a_search_or_the_answer_box_takes_text() {
    let mut s = Screen::new(120, 30);
    s.keys("/ i");
    assert_eq!(s.view(), "board", "i is typed in the search");
    s.keys("Esc Esc");
    let (mut s, _) = inbox(120, 30);
    s.keys("Enter");
    assert_eq!(s.view(), "chat");
    assert!(s.app.view().typing());
    s.keys("i q ?");
    assert_eq!(s.view(), "chat");
    assert!(!s.app.quit && !s.app.help);
    s.assert_shows("› iq?");
}

// ---- Approve, Discard, Approve all ----

#[test]
fn the_kept_calls_show_under_their_chat_with_the_windows_preview_and_why() {
    let (s, rec) = inbox(120, 40);
    // asked for the chat that has calls, with the window's arguments
    assert!(rec.of("pending_actions").contains(&json!({"threadId": TERMINAL})));
    for text in [
        "◆ Approval  Chief in the terminal, 7 Dec 14:02 · 2 to approve",
        "This chat used fetching a web page, a tool from outside Hersir, so Hersir didn't run these.",
        "Move GFW-7 to In progress",
        "move_task",
        "Column  To do → In progress",
        "Save a new version of the note Lessons/Warehouse CSV",
        "memory_write",
        "− It comes once a day.",
        "+ It comes every 15 minutes, in `stock_on_hand`.",
    ] {
        says(&s, text);
    }
}

#[test]
fn approve_runs_the_selected_call_once_and_shows_its_answer() {
    let (mut s, rec) = inbox(120, 40);
    select(&mut s, 1);
    assert!(hint(&s).starts_with("a approve · d discard · A approve all 2"), "{}", hint(&s));
    s.keys("a");
    redraw(&mut s);
    assert_eq!(rec.of("approve_pending_action"), [json!({"id": MOVE})]);
    assert_eq!(rec.writes(), ["approve_pending_action"], "one call, nothing else");
    says(&s, "Approved: move GFW-7 to In progress. The demo data doesn't run it.");
    // it left the list at once; one call waits
    s.assert_hides("Move GFW-7 to In progress");
    s.assert_shows("· 1 to approve");
    assert_eq!(header_count(&s), 8, "the chat still waits");
    // Hersir refuses a second Approve of the same call (the demo as Hersir): its sentence shows, nothing runs again
    let mut said = String::new();
    let source = DemoSource::at(NOW);
    let first = hersir_tui::approvals::approve(&source, MOVE);
    assert!(first.ok, "{first:?}");
    let again = hersir_tui::approvals::approve(&source, MOVE);
    assert!(!again.ok);
    said.push_str(&again.text);
    assert_eq!(said, "It was approved already, so it doesn't run again.");
}

#[test]
fn a_call_that_no_longer_waits_shows_hersirs_sentence() {
    let sentence = "This call no longer waits: it was approved in the window.";
    let (mut s, rec) = inbox_with(120, 40, |rec| {
        rec.refuse("approve_pending_action", sentence);
        rec.refuse("discard_pending_action", "This call no longer waits: it was discarded in the window.");
    });
    select(&mut s, 1);
    s.keys("a");
    redraw(&mut s);
    assert_eq!(rec.of("approve_pending_action").len(), 1);
    says(&s, sentence);
    s.keys("d");
    redraw(&mut s);
    says(&s, "This call no longer waits: it was discarded in the window.");
    // Esc clears what Hersir said, then goes back
    s.keys("Esc");
    s.assert_hides("This call no longer waits");
    assert_eq!(s.view(), "inbox");
    s.keys("Esc");
    assert_eq!(s.view(), "board");
}

#[test]
fn discard_runs_nothing() {
    let (mut s, rec) = inbox(120, 40);
    select(&mut s, 2);
    s.keys("d");
    redraw(&mut s);
    assert_eq!(rec.of("discard_pending_action"), [json!({"id": NOTE})]);
    assert_eq!(rec.writes(), ["discard_pending_action"], "no Approve");
    says(&s, "Discarded: save a new version of the note Lessons/Warehouse CSV.");
    s.assert_hides("Save a new version of the note");
    s.assert_shows("Move GFW-7 to In progress");
    // a, d and A on what isn't a call do nothing (A: no call left to approve but the one shown)
    select(&mut s, 0);
    s.keys("a d");
    assert_eq!(rec.writes(), ["discard_pending_action"]);
}

#[test]
fn approve_all_runs_exactly_the_calls_on_screen_in_their_order() {
    let (mut s, rec) = inbox(120, 40);
    s.keys("A");
    redraw(&mut s);
    assert_eq!(rec.of("approve_pending_actions"), [json!({"ids": [MOVE, NOTE]})]);
    assert_eq!(rec.writes(), ["approve_pending_actions"]);
    says(&s, "Approved: move GFW-7 to In progress. The demo data doesn't run it.");
    says(&s, "Approved: save a new version of the note Lessons/Warehouse CSV.");
    // the chat no longer waits: the Inbox counts one less, as the status bar
    s.assert_hides("Chief in the terminal");
    assert_eq!(header_count(&s), 7);
    assert_eq!(need_you(&s), 7);
}

/// Two chats with calls: Approve all takes them in the order on screen (the newest chat's first); a call that came after
/// the last draw isn't in it.
#[test]
fn approve_all_takes_every_chats_calls_on_screen_and_not_one_that_came_after() {
    let call = |id: &str, thread: &str, line: &str| json!({"id": id, "threadId": thread, "tool": "move_task", "outsideTool": "WebSearch",
        "status": "pending", "createdAt": 1, "preview": {"line": line, "fields": []}});
    let chats = json!([
        {"id": "older", "title": "Older chat", "kind": null, "waiting": false, "updatedAt": 10, "pendingActions": 1},
        {"id": "newer", "title": "Newer chat", "kind": null, "waiting": false, "updatedAt": 20, "pendingActions": 2}
    ]);
    let (c1, c2, c3) = (call("o1", "older", "Older one"), call("n1", "newer", "Newer one"), call("n2", "newer", "Newer two"));
    let (mut s, rec) = inbox_with(120, 40, |rec| {
        rec.answer("list_chat_threads", chats.clone());
        rec.answer_for("pending_actions", "older", json!([c1]));
        rec.answer_for("pending_actions", "newer", json!([c2, c3]));
        rec.answer("approve_pending_actions", json!([]));
    });
    s.assert_shows("Newer one");
    s.assert_shows("Older one");
    says(&s, "This chat used web search, a tool from outside Hersir, so Hersir didn't run these.");
    // a third call arrives in the newer chat: Hersir says so, the app loads it, but it isn't drawn before A
    let mut more = chats.clone();
    more[1]["pendingActions"] = json!(3);
    rec.answer("list_chat_threads", more);
    rec.answer_for("pending_actions", "newer", json!([call("n1", "newer", "Newer one"), call("n2", "newer", "Newer two"), call("n3", "newer", "Came later")]));
    s.app.pending.tables.insert("pending_actions".into());
    s.app.pending.tables.insert("chat_threads".into());
    s.app.refresh();
    s.app.key(crate::support::key("A"));
    assert_eq!(rec.of("approve_pending_actions"), [json!({"ids": ["n1", "n2", "o1"]})]);
    // drawn, the new call shows; A now takes it too
    redraw(&mut s);
    s.assert_shows("Came later");
}

#[test]
fn approve_all_says_how_many_no_longer_waited() {
    let (mut s, _) = inbox_with(120, 40, |rec| {
        rec.answer("approve_pending_actions", json!([{"id": MOVE, "threadId": TERMINAL, "tool": "move_task", "status": "approved",
            "resultMd": "Approved: moved GFW-7 to In progress."}]));
    });
    s.keys("A");
    redraw(&mut s);
    says(&s, "Approved: moved GFW-7 to In progress. 1 call no longer waited.");
}

/// The thread "Chief in the terminal" (GA-407): your own chat, not the Chief's question, with calls that wait. They show
/// and are approved like any chat's; × doesn't remove it (only deciding its calls does), and says so.
#[test]
fn the_chief_in_the_terminals_calls_show_and_are_approved_like_any_chats() {
    let (mut s, rec) = inbox(120, 40);
    select(&mut s, 0);
    assert_eq!(hint(&s), "Enter answer · A approve all 2");
    s.keys("x");
    redraw(&mut s);
    assert!(rec.of("dismiss_chat").is_empty());
    says(&s, "This chat stays in the Inbox until you approve or discard each of its calls.");
    select(&mut s, 2);
    s.keys("a");
    redraw(&mut s);
    assert_eq!(rec.of("approve_pending_action"), [json!({"id": NOTE})]);
    select(&mut s, 1);
    s.keys("d");
    redraw(&mut s);
    assert_eq!(rec.of("discard_pending_action"), [json!({"id": MOVE})]);
    s.assert_hides("Chief in the terminal");
    assert_eq!(header_count(&s), 7);
}

// ---- the Chief's chats: the answer box, $EDITOR, × ----

#[test]
fn enter_on_a_chat_opens_its_answer_box_and_enter_sends_the_answer() {
    let (mut s, rec) = inbox(120, 40);
    select(&mut s, 3);
    assert_eq!(hint(&s), "Enter answer · x dismiss");
    s.keys("Enter");
    assert_eq!(s.view(), "chat");
    assert!(s.app.view().typing(), "the box takes text");
    redraw(&mut s);
    // the chat's messages as terminal text, and the box
    s.assert_shows("◆ Question  GFW-5: a wishlist in the browser, or after signing in?");
    s.assert_shows("Enter send · Esc leave the box");
    let messages = demo_json("chat_messages")["$answers"][QUESTION].clone();
    let body = messages[0]["bodyMd"].as_str().unwrap();
    let first_words: String = body.split_whitespace().take(4).collect::<Vec<_>>().join(" ");
    s.assert_shows(&first_words.replace(['*', '`'], ""));
    s.typed("In the browser, please");
    s.assert_shows("› In the browser, please");
    s.keys("Enter");
    redraw(&mut s);
    assert_eq!(rec.of("send_chat"), [json!({"threadId": QUESTION, "text": "In the browser, please", "cli": null, "files": []})]);
    says(&s, "Sent. The Chief's reply shows here when it is done.");
    s.assert_shows("In the browser, please");
    assert!(!s.app.view().typing(), "the box is empty and left");
    // back in the Inbox the chat no longer waits (answered, as in the window)
    s.keys("Esc");
    assert_eq!(s.view(), "inbox");
    redraw(&mut s);
    s.assert_hides("GFW-5: a wishlist");
    assert_eq!(header_count(&s), 7);
    assert_eq!(need_you(&s), 7);
}

#[test]
fn an_empty_answer_or_a_refused_send_is_said_and_nothing_is_lost() {
    let (mut s, rec) = inbox_with(120, 40, |rec| rec.refuse("send_chat", "The Chief answers in another chat now: try again in a moment."));
    select(&mut s, 3);
    s.keys("Enter Enter");
    redraw(&mut s);
    assert!(rec.of("send_chat").is_empty());
    says(&s, "Nothing was sent: the answer is empty.");
    s.typed("Yes");
    s.keys("Enter");
    redraw(&mut s);
    says(&s, "Couldn't send it: The Chief answers in another chat now: try again in a moment.");
    s.assert_shows("› Yes");
}

#[test]
fn e_opens_the_editor_with_the_box_s_text_and_what_it_saves_is_sent() {
    let (mut s, rec) = inbox(120, 40);
    select(&mut s, 3);
    s.keys("Enter");
    s.typed("Start of it");
    s.keys("Esc");
    assert!(!s.app.view().typing());
    s.keys("e");
    let (pane, text) = s.app.edit.take().expect("e asks for $EDITOR");
    assert_eq!(text, "Start of it");
    assert_eq!(pane, s.app.focus);
    // the editor saved a longer answer: that is sent, its trailing line end left off
    s.app.edited(pane, Ok("Start of it, and more.\n\nA second paragraph.\n".into()));
    redraw(&mut s);
    assert_eq!(rec.of("send_chat"), [json!({"threadId": QUESTION, "text": "Start of it, and more.\n\nA second paragraph.", "cli": null, "files": []})]);
    says(&s, "Sent. The Chief's reply shows here when it is done.");
    s.assert_shows("A second paragraph.");
    // an editor that didn't open: why, and nothing sent
    s.keys("e");
    let (pane, _) = s.app.edit.take().unwrap();
    s.app.edited(pane, Err("Couldn't open nano: No such file or directory. Set $VISUAL or $EDITOR to the editor you use.".into()));
    redraw(&mut s);
    assert_eq!(rec.of("send_chat").len(), 1);
    s.assert_shows("Couldn't open nano");
    // in the box, e is a letter
    s.keys("Enter e");
    assert!(s.app.edit.is_none());
}

#[test]
fn the_editor_is_visual_then_editor_split_as_a_shell_does_else_nano_or_notepad() {
    let env = |pairs: &'static [(&'static str, &'static str)]| move |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string());
    assert_eq!(editor::command(env(&[("VISUAL", "code --wait"), ("EDITOR", "vim")])), ["code", "--wait"]);
    assert_eq!(editor::command(env(&[("EDITOR", "vim")])), ["vim"]);
    assert_eq!(editor::command(env(&[("VISUAL", "   "), ("EDITOR", "hx")])), ["hx"]);
    let fallback = if cfg!(windows) { "notepad" } else { "nano" };
    assert_eq!(editor::command(env(&[])), [fallback]);
    assert_eq!(editor::split("'/Applications/Sublime Text.app/sl' -w"), ["/Applications/Sublime Text.app/sl", "-w"]);
    assert_eq!(editor::split("emacsclient -t -a \"\""), ["emacsclient", "-t", "-a", ""]);
    assert_eq!(editor::split("  nvim   "), ["nvim"]);
    if !cfg!(windows) {
        assert_eq!(editor::split("my\\ editor --flag"), ["my editor", "--flag"]);
    }
}

#[test]
fn x_dismisses_the_chiefs_chat_and_it_leaves_the_inbox_as_in_the_window() {
    let (mut s, rec) = inbox(120, 40);
    select(&mut s, 3);
    s.keys("x");
    redraw(&mut s);
    assert_eq!(rec.of("dismiss_chat"), [json!({"threadId": QUESTION})]);
    says(&s, "Dismissed: “GFW-5: a wishlist in the browser, or after signing in?” no longer waits for you.");
    s.assert_hides("◆ Question");
    assert_eq!(header_count(&s), 7);
    assert_eq!(need_you(&s), 7);
    // from the chat view too
    let (mut s, rec) = inbox(120, 40);
    select(&mut s, 3);
    s.keys("Enter Esc x");
    redraw(&mut s);
    assert_eq!(rec.of("dismiss_chat"), [json!({"threadId": QUESTION})]);
    s.assert_shows("Dismissed: this chat no longer waits for you.");
    s.keys("Esc");
    redraw(&mut s);
    assert_eq!(header_count(&s), 7);
}

// ---- Clear hold and OK ----

/// The item of the card `id` in the demo's Inbox.
fn card_item(id: &str) -> usize {
    ["KADE-5", "GFW-6", "GFW-5", "GFW-2", "KADE-3", "GFW-8"].iter().position(|c| *c == id).unwrap() + 4
}

fn task_id(identifier: &str) -> String {
    demo_json("list_tasks").as_array().unwrap().iter().find(|t| t["identifier"] == identifier).unwrap()["id"].as_str().unwrap().to_string()
}

#[test]
fn clear_hold_takes_a_cards_hold_off_as_the_window_does() {
    let (mut s, rec) = inbox(120, 40);
    select(&mut s, card_item("GFW-5"));
    assert_eq!(hint(&s), "Enter open · c clear hold");
    // o on a hold that isn't GA-101's says so: c clears it
    s.keys("o");
    redraw(&mut s);
    assert!(rec.of("update_task").is_empty());
    says(&s, "GFW-5 doesn't wait for your OK: c clears its hold.");
    s.keys("c");
    redraw(&mut s);
    // the window's updateTask(id, { hold: "" })
    assert_eq!(rec.of("update_task"), [json!({"id": task_id("GFW-5"), "patch": {"hold": ""}})]);
    s.assert_shows("GFW-5 is off hold.");
    s.assert_hides("◆ GFW-5 ");
    assert_eq!(header_count(&s), 7);
    assert_eq!(need_you(&s), 7);
    // Run this for me's card: its hold off too
    select(&mut s, card_item("KADE-5"));
    s.keys("c");
    redraw(&mut s);
    assert_eq!(rec.of("update_task").last().unwrap(), &json!({"id": task_id("KADE-5"), "patch": {"hold": ""}}));
    s.assert_hides("Run this for me");
}

#[test]
fn ok_takes_the_hold_off_a_card_that_waits_for_your_ok_and_only_you_is_said() {
    let (mut s, rec) = inbox(120, 40);
    select(&mut s, card_item("GFW-6"));
    s.assert_shows("Waits for your OK");
    // only you take this hold off: said on the card, not a failure
    assert_eq!(hint(&s), "Enter open · o OK: only you take this hold off");
    s.keys("o");
    redraw(&mut s);
    assert_eq!(rec.of("update_task"), [json!({"id": "demo-task-gfw-6", "patch": {"hold": ""}})]);
    says(&s, "OK: GFW-6 is off hold, so its column's agents can start it.");
    s.assert_hides("◆ GFW-6 ");
    assert_eq!(header_count(&s), 7);
}

#[test]
fn clear_hold_on_a_card_not_on_hold_or_refused_by_hersir_is_said() {
    let sentence = "Only Jefsev takes this hold off: it waits for his OK after a tool from outside Hersir.";
    let (mut s, rec) = inbox_with(120, 40, |rec| rec.refuse("update_task", sentence));
    select(&mut s, card_item("GFW-2"));
    s.keys("c");
    redraw(&mut s);
    assert!(rec.of("update_task").is_empty());
    s.assert_shows("GFW-2 isn't on hold: it waits for you in Review.");
    select(&mut s, card_item("GFW-6"));
    s.keys("o");
    redraw(&mut s);
    says(&s, sentence);
    assert!(!s.app.quit);
    assert_eq!(s.view(), "inbox");
    s.assert_shows("◆ GFW-6 ");
}

// ---- Enter ----

#[test]
fn enter_on_a_card_opens_it_and_on_a_call_its_chat() {
    let (mut s, _) = inbox(120, 40);
    select(&mut s, card_item("GFW-5"));
    s.keys("Enter");
    assert_eq!(s.view(), "card");
    s.assert_shows("GFW-5");
    s.assert_shows("Wishlist: save a");
    s.keys("Esc");
    assert_eq!(s.view(), "inbox");
    assert_eq!(hint(&s), "Enter open · c clear hold", "the selection stays on GFW-5");
    select(&mut s, 1);
    s.keys("Enter");
    assert_eq!(s.view(), "chat");
    s.assert_shows("Chief in the terminal, 7 Dec 14:02");
}

/// The Inbox (GA-410) and a card's changes (GA-411) side by side: `c` is the Inbox's Clear hold, and on a card opened
/// from the Inbox its changes; Esc goes back from the changes to the card and from the card to the Inbox, where `c`
/// clears the hold. Each view's keys are its own.
#[test]
fn c_clears_a_hold_in_the_inbox_and_opens_a_cards_changes_on_the_card() {
    let (mut s, rec) = inbox(120, 40);
    select(&mut s, card_item("GFW-5"));
    s.keys("Enter");
    assert_eq!(s.view(), "card");
    s.keys("c");
    assert_eq!(s.view(), "changes", "c on the card opens its changes");
    assert!(rec.of("update_task").is_empty(), "c on the card doesn't clear its hold");
    assert_eq!(rec.of("card_changes"), [json!({"taskId": task_id("GFW-5")})]);
    s.keys("Esc");
    assert_eq!(s.view(), "card");
    s.keys("Esc");
    assert_eq!(s.view(), "inbox");
    assert_eq!(hint(&s), "Enter open · c clear hold", "the selection stays on GFW-5");
    s.keys("c");
    redraw(&mut s);
    assert_eq!(s.view(), "inbox", "c in the Inbox stays in the Inbox");
    assert_eq!(rec.of("update_task"), [json!({"id": task_id("GFW-5"), "patch": {"hold": ""}})]);
    s.assert_shows("GFW-5 is off hold.");
}

// ---- live ----

/// A new hold, a card reaching Review on you, a chat that waits and a kept call show within a second, without a key.
#[test]
fn what_needs_you_shows_within_a_second_without_a_key() {
    let fake = FakeHersir::start();
    let (mut s, rx) = screen(&fake, 120, 60);
    s.keys("i");
    assert_eq!(s.view(), "inbox");
    assert_eq!(header_count(&s), 8);
    let mut tasks = demo_json("list_tasks");
    // a new hold
    let set = |tasks: &mut Value, id: &str, k: &str, v: Value| {
        tasks.as_array_mut().unwrap().iter_mut().find(|t| t["identifier"] == id).unwrap()[k] = v;
    };
    set(&mut tasks, "KADE-4", "hold", json!("needs_decision"));
    set(&mut tasks, "KADE-4", "holdReason", json!("Which map provider?"));
    fake.answer("list_tasks", tasks.clone());
    fake.emit("rows-changed", json!({"table": "tasks"}));
    pump_until(&mut s, &rx, SECOND, "a new hold", |s| s.shows("◆ KADE-4 ") && s.shows("Which map provider?"));
    assert_eq!(header_count(&s), 9);
    assert_eq!(need_you(&s), 9);
    // a card reaching Review on you
    let review = "01a1b19a-2be3-7530-93d0-5b44253d28dd";
    set(&mut tasks, "KADE-1", "stateId", json!(review));
    set(&mut tasks, "KADE-1", "stateName", json!("Review"));
    set(&mut tasks, "KADE-1", "stateCategory", json!("review"));
    set(&mut tasks, "KADE-1", "assigneeId", demo_json("you_id"));
    fake.answer("list_tasks", tasks.clone());
    fake.emit("rows-changed", json!({"table": "tasks"}));
    pump_until(&mut s, &rx, SECOND, "a card in Review on you", |s| s.shows("◆ KADE-1 ") && s.shows("Review · My team 3"));
    // a chat that waits
    let mut chats = demo_json("list_chat_threads");
    chats.as_array_mut().unwrap().push(json!({"id": "new-q", "title": "Ship GFW-8 today?", "kind": "question", "waiting": true,
        "updatedAt": NOW, "pendingActions": 0, "tasks": ["GFW-8"]}));
    fake.answer("list_chat_threads", chats.clone());
    fake.emit("rows-changed", json!({"table": "chat_threads"}));
    pump_until(&mut s, &rx, SECOND, "a chat that waits", |s| s.shows("◆ Question  Ship GFW-8 today?") && s.shows("From the Chief 3"));
    assert_eq!(header_count(&s), 11);
    // a kept call, in a chat of yours: Hersir sends rows-changed for pending_actions and chat_threads (pending.rs)
    let mine = chats.as_array_mut().unwrap().iter_mut().find(|c| c["id"] == "demo-chat-mine").unwrap();
    mine["pendingActions"] = json!(1);
    mine["outsideTool"] = json!("mcp__otus__search");
    fake.answer("list_chat_threads", chats.clone());
    let mut by_thread = demo_json("pending_actions");
    by_thread["$answers"]["demo-chat-mine"] = json!([{"id": "kept", "threadId": "demo-chat-mine", "tool": "memory_write", "outsideTool": "mcp__otus__search",
        "status": "pending", "createdAt": NOW, "preview": {"line": "Save the note Release/Notes", "fields": [{"label": "Note", "value": "Release/Notes"}],
        "text": "# Release notes"}}]);
    fake.answer("pending_actions", by_thread);
    fake.emit("rows-changed", json!({"table": "pending_actions"}));
    fake.emit("rows-changed", json!({"table": "chat_threads"}));
    pump_until(&mut s, &rx, SECOND, "a kept call", |s| s.shows("Save the note Release/Notes") && s.shows("Plan the release notes"));
    says(&s, "This chat used search on the otus server, a tool from outside Hersir, so Hersir didn't run this.");
    assert_eq!(header_count(&s), 12);
    assert_eq!(need_you(&s), 12);
}

/// A call kept in the Chief in the terminal's thread: Hersir says so as for any chat (rows-changed for pending_actions
/// and chat_threads, src-tauri's pending.rs) and with chat-changed (contract C2). It shows, and its count.
#[test]
fn a_call_kept_in_the_terminals_thread_shows_within_a_second() {
    let fake = FakeHersir::start();
    let (mut s, rx) = screen(&fake, 120, 60);
    s.keys("i");
    let mut chats = demo_json("list_chat_threads");
    chats.as_array_mut().unwrap().iter_mut().find(|c| c["id"] == TERMINAL).unwrap()["pendingActions"] = json!(3);
    let mut calls = demo_json("pending_actions")["$answers"][TERMINAL].clone();
    calls.as_array_mut().unwrap().push(json!({"id": "third", "threadId": TERMINAL, "tool": "create_task", "outsideTool": "WebFetch",
        "status": "pending", "createdAt": NOW, "preview": {"line": "Add the card Size guide for kids", "fields": []}}));
    let mut by_thread = demo_json("pending_actions");
    by_thread["$answers"][TERMINAL] = calls;
    fake.answer("list_chat_threads", chats);
    fake.answer("pending_actions", by_thread);
    fake.emit("rows-changed", json!({"table": "pending_actions"}));
    fake.emit("rows-changed", json!({"table": "chat_threads"}));
    fake.emit("chat-changed", Value::Null);
    pump_until(&mut s, &rx, SECOND, "the third call", |s| s.shows("Add the card Size guide for kids") && s.shows("· 3 to approve"));
}

/// The Chief's reply shows in the open chat when it is a message (chat-events with one), not while it is written; while
/// it answers the chat says so (chat-changed, chat_live).
#[test]
fn the_chiefs_reply_shows_when_it_is_done() {
    let fake = FakeHersir::start();
    let (mut s, rx) = screen(&fake, 120, 40);
    s.keys("i g j j j Enter");
    assert_eq!(s.view(), "chat");
    s.typed("In the browser, please");
    s.keys("Enter");
    let sent: Vec<Value> = fake.calls().into_iter().filter(|(c, _)| c == "send_chat").map(|(_, a)| a).collect();
    assert_eq!(sent, [json!({"threadId": QUESTION, "text": "In the browser, please", "cli": null, "files": []})]);
    // the Chief starts answering
    fake.answer("chat_live", json!([{"threadId": QUESTION, "runId": "r1", "draft": "", "tool": null}]));
    fake.emit("chat-changed", Value::Null);
    pump_until(&mut s, &rx, SECOND, "the Chief is answering", |s| s.shows("● The Chief is answering…"));
    // text being written isn't shown
    fake.emit("chat-events", json!({"threadId": QUESTION, "events": [{"kind": "delta", "text": "Good, then the wish", "seq": 1}]}));
    assert!(!crate::live::pump(&mut s, &rx, std::time::Duration::from_millis(400), |s| s.shows("Good, then the wish")));
    // its message: shown at once
    let mut messages = demo_json("chat_messages")["$answers"][QUESTION].clone();
    messages.as_array_mut().unwrap().push(json!({"id": "m-you", "threadId": QUESTION, "role": "user", "authorName": "You",
        "bodyMd": "In the browser, please", "createdAt": NOW}));
    messages.as_array_mut().unwrap().push(json!({"id": "m-reply", "threadId": QUESTION, "role": "agent", "authorName": "Chief",
        "bodyMd": "Good, then the wishlist lives in **localStorage** and GFW-5 goes on.", "createdAt": NOW}));
    fake.answer("chat_messages", messages);
    fake.answer("chat_live", json!([]));
    fake.emit("chat-events", json!({"threadId": QUESTION, "events": [{"kind": "message", "message": {"id": "m-reply"}}]}));
    fake.emit("chat-changed", Value::Null);
    pump_until(&mut s, &rx, SECOND, "the reply", |s| s.shows("Good, then the wishlist lives in localStorage and GFW-5 goes on.") && !s.shows("The Chief is answering"));
}

// ---- the keys ----

#[test]
fn the_inbox_and_chat_keys_are_in_design_terminal_md_and_question_mark_lists_them() {
    let doc = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../design/terminal.md")).unwrap();
    let keys_part = &doc[doc.find("## Keys").unwrap()..doc.find("## Colours").unwrap()];
    let table = |title: &str| -> Vec<String> {
        let start = keys_part.find(&format!("### {title}\n")).unwrap_or_else(|| panic!("### {title}"));
        let rest = &keys_part[start..];
        let end = rest[4..].find("\n### ").map(|e| e + 4).unwrap_or(rest.len());
        rest[..end].lines().filter(|l| l.starts_with("| `")).flat_map(|l| {
            let cell = l.split('|').nth(1).unwrap();
            cell.split('`').skip(1).step_by(2).map(str::to_string).collect::<Vec<_>>()
        }).collect()
    };
    assert!(table("Every view").contains(&"i".to_string()));
    let help = |s: &Screen| -> String {
        let rows = s.rows();
        let top = rows.iter().position(|r| r.contains("┌") && r.contains(" Keys ")).unwrap_or_else(|| panic!("the keys show:\n{}", s.text()));
        let left = rows[top].chars().position(|c| c == '┌').unwrap();
        let right = rows[top].chars().position(|c| c == '┐').unwrap();
        let mut out = Vec::new();
        for row in &rows[top + 1..] {
            if row.chars().nth(left) == Some('└') {
                break;
            }
            out.push(row.chars().skip(left + 1).take(right - left - 1).collect::<String>());
        }
        out.join(" ").split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let collapse = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    for (title, view, keys) in [("Inbox", "inbox", "i ?"), ("Chat", "chat", "i g j j j Enter Esc ?")] {
        let documented = table(title);
        assert!(documented.len() >= 6, "### {title} has keys: {documented:?}");
        let mut s = Screen::new(120, 70);
        s.keys(keys);
        assert!(s.app.help, "? shows the keys on the {view}");
        let text = help(&s);
        assert!(text.contains(title), "{text}");
        for k in &documented {
            assert!(text.contains(k.as_str()), "{k:?} ({title} in design/terminal.md) isn't in ? on the {view}: {text}");
        }
        // and every key the view lists shows, with what it does; the global i too
        let info = VIEWS.iter().find(|v| v.name == view).unwrap();
        for k in info.keys {
            let line = format!("{} {}", collapse(k.keys), collapse(k.what));
            assert!(text.contains(&line), "{line:?} on the {view}: {text}");
        }
        assert!(text.contains("i The Inbox: what needs you"), "{text}");
    }
    // the Inbox's keys in its table do what it says there: a d A c o x are the Inbox's own. Each view has its own keys:
    // the board has a (a card's actions, GA-412) and the card has a d A c o x for its own actions (GA-411's c its
    // changes, GA-412's the rest); in the Inbox they stay Approve, Discard, Approve all, Clear hold, OK and ×
    for k in ["a", "d", "A", "c", "o", "x"] {
        assert!(table("Inbox").contains(&k.to_string()), "{k} in ### Inbox");
        assert_eq!(table("Board").contains(&k.to_string()), k == "a", "{k} on the board: only a, the selected card's actions (GA-412)");
        assert!(table("Card").contains(&k.to_string()), "{k} on the card (GA-411, GA-412)");
    }
}

// ---- the layout ----

/// No row of the pane draws past its right edge, the selected item is in sight, every heading and item that shows is
/// whole or ends with …, the header and the bottom line are where they belong.
fn check_layout(s: &Screen) {
    let a = s.app.areas[s.app.focus];
    let rows = pane(s);
    assert!(rows[0].starts_with(" Inbox ") || rows[0].starts_with(" ◆ ") || rows[0].starts_with(" "), "the header: {:?}", rows[0]);
    for (i, row) in rows.iter().enumerate() {
        assert!(row.chars().count() <= a.width as usize, "row {i} is wider than the pane at {}:\n{}", s.width(), s.text());
    }
    // the margin on the left of the list
    for y in a.y + 1..a.y + a.height - 1 {
        assert_eq!(s.cell(a.x, y).symbol(), " ", "the list's left margin, row {y}:\n{}", s.text());
    }
    // the Chief's pane and the board's don't meet but at the line
    if s.width() >= 120 {
        let chief = s.app.areas[0];
        for y in 0..s.height() - 1 {
            assert_eq!(s.cell(chief.x + chief.width, y).symbol(), "│", "the line between the panes, row {y}:\n{}", s.text());
        }
    }
    // the status bar is whole
    let bar = s.row(s.height() - 1);
    assert!(bar.contains("◆ 8 need you") && bar.contains("Test data"), "{bar}");
}

#[test]
fn snapshots_of_the_inbox_at_each_width() {
    for &(w, h) in SIZES {
        let (mut s, _) = inbox(w, h);
        snapshot(&format!("inbox_{w}"), &s.text());
        check_layout(&s);
        // the whole list at this width: every word of every title, line and reason that wraps is there whole
        s.resize(w, 200);
        redraw(&mut s);
        // the list without the rows between its end and the bottom line
        let mut whole = pane(&s);
        let bottom = whole.pop().unwrap();
        while whole.last().is_some_and(|l| l.is_empty()) {
            whole.pop();
        }
        whole.push(bottom);
        snapshot(&format!("inbox_{w}_whole"), &(whole.join("\n") + "\n"));
        let text = pane(&s).join(" ");
        let words = |t: &str| t.split_whitespace().map(str::to_string).collect::<Vec<_>>();
        for reason in ["The Frontend Agent needs adb to put the driver app on the test phone.", "sudo pacman -S android-tools",
            "This chat used fetching a web page, a tool from outside Hersir, so Hersir didn't run these."] {
            let joined = words(&text).join(" ");
            assert!(joined.contains(&words(reason).join(" ")), "{reason:?} whole at {w}:\n{}", pane(&s).join("\n"));
        }
        s.resize(w, h);
    }
}

#[test]
fn snapshots_of_a_chat_at_each_width() {
    for &(w, h) in SIZES {
        let (mut s, _) = inbox(w, h);
        select(&mut s, 3);
        s.keys("Enter");
        redraw(&mut s);
        snapshot(&format!("chat_question_{w}"), &s.text());
        let a = s.app.areas[s.app.focus];
        let rows = pane(&s);
        for (i, row) in rows.iter().enumerate() {
            assert!(row.chars().count() <= a.width as usize, "row {i} past the pane at {w}");
        }
        // the box: a rule, the answer line, its keys, at the bottom of the pane
        let n = rows.len();
        assert!(rows[n - 3].chars().all(|c| c == '─'), "the box's rule at {w}: {:?}", rows[n - 3]);
        assert!(rows[n - 2].starts_with(" ›"), "the answer line at {w}: {:?}", rows[n - 2]);
        assert_eq!(rows[n - 1].trim(), "Enter send · Esc leave the box", "at {w}");
        // a long answer: its end in sight, the box one line
        s.typed(&"word ".repeat(40));
        s.typed("last");
        let rows = pane(&s);
        assert!(rows[n - 2].starts_with(" › …") && rows[n - 2].ends_with("last"), "at {w}: {:?}", rows[n - 2]);
        assert!(rows[n - 2].chars().count() <= a.width as usize);
    }
}

/// No size makes the Inbox or the chat panic, growing and shrinking, with something said and an answer typed.
#[test]
fn every_size_draws_the_inbox_and_the_chat_without_a_panic() {
    let widths = [1, 2, 5, 10, 20, 30, 40, 59, 60, 61, 79, 80, 119, 120, 159, 160, 240];
    let heights = [1, 2, 3, 4, 5, 6, 8, 12, 24, 40];
    for keys in ["i", "i j a", "i g j j j Enter", "i g j j j Enter Enter", "i g j j j Enter E s c"] {
        let (mut s, _) = recorded_with(80, 24, |_| {});
        s.keys(keys);
        for &w in &widths {
            for &h in &heights {
                s.resize(w, h);
            }
        }
        for &h in heights.iter().rev() {
            for &w in widths.iter().rev() {
                s.resize(w, h);
            }
        }
    }
}

// ---- with At work and a run's log (GA-409, merged) ----

/// `i` and `w` both stay keys of every view: the Inbox opens over At work and a run's log, and At work over the Inbox and
/// a chat (outside its answer box), each in the board's pane, Esc back to the view under it; `?` lists both.
#[test]
fn i_and_w_open_the_inbox_and_at_work_over_each_other() {
    let mut s = Screen::new(160, 30);
    s.keys("w");
    assert_eq!(s.view(), "work");
    s.keys("i");
    assert_eq!(s.view(), "inbox");
    s.assert_shows("Inbox 8");
    s.keys("Esc");
    assert_eq!(s.view(), "work");
    s.keys("Esc i");
    assert_eq!(s.view(), "inbox");
    s.keys("w");
    assert_eq!(s.view(), "work");
    s.assert_shows("At work 3");
    s.keys("Esc");
    assert_eq!(s.view(), "inbox");
    // from a run's log
    s.keys("Esc");
    crate::runs::open_run(&mut s, crate::runs::GFW_1, crate::runs::GFW_1_LIVE);
    s.keys("i");
    assert_eq!(s.view(), "inbox");
    s.keys("Esc");
    assert_eq!(s.view(), "run");
    // from a chat: w is a letter in the answer box, At work outside it
    let mut s = Screen::new(120, 30);
    s.keys("i g j j j Enter");
    assert_eq!(s.view(), "chat");
    s.keys("w");
    assert_eq!(s.view(), "chat", "w is typed in the box");
    s.assert_shows("› w");
    s.keys("Esc w");
    assert_eq!(s.view(), "work");
    s.keys("Esc");
    assert_eq!(s.view(), "chat");
    // ? lists both under Every view
    let global: Vec<&str> = s.app.help_keys()[0].1.iter().map(|k| k.keys).collect();
    assert!(global.contains(&"i") && global.contains(&"w"), "{global:?}");
    s.keys("?");
    s.assert_shows("At work: the runs that work now");
    s.assert_shows("The Inbox: what needs you");
}

/// What Hersir says changed in one batch reaches every view: a live run's new events don't hide a chat's new message,
/// and a chat's events don't make a run's new events load anything again.
#[test]
fn a_batch_with_run_events_and_chat_events_reaches_both() {
    use hersir_tui::live::{Changed, Live};
    let run = |seq: u64| Live::Event { name: "run-events".into(), payload: json!({"runId": "r1", "events": [{"seq": seq}]}) };
    let reply = Live::Event { name: "chat-events".into(), payload: json!({"threadId": QUESTION, "events": [{"kind": "message"}]}) };
    let mut c = Changed::default();
    c.add(&run(1));
    assert!(c.only_run_events() && !c.chat(QUESTION) && !c.is_empty());
    c.add(&reply);
    c.add(&run(2));
    assert!(!c.only_run_events(), "a chat's message may change a read");
    assert!(c.chat(QUESTION) && !c.chat(TERMINAL));
    assert_eq!(c.run_events["r1"], [json!({"seq": 1}), json!({"seq": 2})]);
    let mut c = Changed::default();
    c.add(&Live::Event { name: "chat-changed".into(), payload: Value::Null });
    assert!(c.chat_live && !c.is_empty() && !c.only_run_events());

    // end to end: At work over the waiting chat; the run's new step and the Chief's reply come together
    let fake = FakeHersir::start();
    let (mut s, rx) = screen(&fake, 120, 40);
    s.keys("i g j j j Enter Esc w");
    assert_eq!(s.view(), "work");
    let mut messages = demo_json("chat_messages")["$answers"][QUESTION].clone();
    messages.as_array_mut().unwrap().push(json!({"id": "m-reply", "threadId": QUESTION, "role": "agent", "authorName": "Chief",
        "bodyMd": "Then the wishlist lives in **localStorage**.", "createdAt": NOW}));
    let mut by_thread = demo_json("chat_messages");
    by_thread["$answers"][QUESTION] = messages;
    fake.answer("chat_messages", by_thread);
    let asked = || fake.calls().iter().filter(|(c, a)| c == "chat_messages" && a["threadId"] == QUESTION).count();
    let before = asked();
    fake.emit("run-events", json!({"runId": crate::runs::GFW_1_LIVE, "events": [crate::runs::step(24)]}));
    fake.emit("chat-events", json!({"threadId": QUESTION, "events": [{"kind": "message", "message": {"id": "m-reply"}}]}));
    // both while At work is on top: the step shows, and the chat under it loads its messages again
    pump_until(&mut s, &rx, SECOND, "the run's new step in At work and the chat loaded again", |s| {
        s.shows(&crate::runs::step_text(24)) && asked() > before
    });
    assert_eq!(s.view(), "work");
    let loads = asked();
    s.keys("Esc");
    assert_eq!(s.view(), "chat");
    s.assert_shows("Then the wishlist lives in localStorage.");
    assert_eq!(asked(), loads, "the chat had its reply already: Esc loads nothing");
}
