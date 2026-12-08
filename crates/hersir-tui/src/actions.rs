//! A card's actions (GA-412): everything the window lets you do with a card, each with the window's own command
//! (`src/api.ts`): a new card, its title, description and acceptance criteria, its column and its place in it, its
//! assignee, labels, priority, builds on and testing, a comment, archive and restore, Run, Stop and Continue, Clear hold
//! and OK. They are asked for with a key on the card (and on the board, for the selected card), from the actions menu
//! (`a`, `>card edit`), from the run view (Stop, Continue) and with the commands (`>card move`, …); each asks as
//! `Reply::Do`, which the program runs here with what it needs.
//!
//! Every change goes through Hersir, which checks its rules: a refusal shows Hersir's sentence in the status line and
//! changes nothing. What a write changed loads again at once (`Reply::Wrote`), and again as Hersir's own events say
//! (`rows-changed`, `runs-changed`); nothing is changed on screen by guessing. What changes more than one card asks
//! first (`Form::confirm`).
use crate::cmdline::{Pick, Preview};
use crate::commands;
use crate::finder::{Finder, Item};
use crate::form::{Answers, Ask, Form, Question};
use crate::model::{Team, priority_name};
use crate::source::Commands;
use crate::text;
use crate::views::{About, Act, Ctx, Reply, Write};
use gizai_core::model::{Run, Task};
use serde_json::{Value, json};

/// What a card's writes change, for `Reply::Wrote`.
const TASK: &[&str] = &["tasks"];
const COMMENTS: &[&str] = &["comments", "tasks"];
const RUNS: &[&str] = &["runs", "tasks"];

/// An action on a card, asked for (`Reply::Do`): the card, the action (`ACTIONS`' name), its argument when it has one
/// (a column's id, who, a label, a note), and the run it is about (Stop and Continue from the run view or a run
/// selected on the card; None: the card's live or latest run).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Do {
    pub card: String,
    pub action: &'static str,
    pub arg: Option<String>,
    pub run: Option<String>,
    /// What the list Enter was in shows as the card's (the `✓` labels or cards it builds on, as of the list's last
    /// write): the label or card is taken or left from these, as the window's picker does from its own copy.
    pub taken: Option<Vec<String>>,
}

impl Do {
    pub fn new(card: impl Into<String>, action: &'static str) -> Do {
        Do { card: card.into(), action, arg: None, run: None, taken: None }
    }

    pub fn taken(mut self, taken: Vec<String>) -> Do {
        self.taken = Some(taken);
        self
    }

    pub fn arg(mut self, arg: Option<String>) -> Do {
        self.arg = arg;
        self
    }

    pub fn run(mut self, run: Option<String>) -> Do {
        self.run = run;
        self
    }
}

/// A card's action: its name (the command's word after `>card`), its key on the card, what it does, and whether it is
/// one of this card's now (the actions menu lists those).
pub struct Action {
    pub name: &'static str,
    pub key: &'static str,
    pub what: &'static str,
    pub when: fn(&Task, &Ctx) -> bool,
}

const fn action(name: &'static str, key: &'static str, what: &'static str, when: fn(&Task, &Ctx) -> bool) -> Action {
    Action { name, key, what, when }
}

/// Every action of a card, in the order the actions menu lists them.
pub const ACTIONS: &[Action] = &[
    action("title", "r", "Rename: edit the title", on_board),
    action("description", "d", "Edit the description in your editor", on_board),
    action("criteria", "A", "Edit the acceptance criteria in your editor", on_board),
    action("move", "m", "Move to another column", on_board),
    action("up", "K", "Move up in its column", on_board),
    action("down", "J", "Move down in its column", on_board),
    action("assign", "@", "Assignee: a person or an agent", on_board),
    action("label", "#", "Labels", on_board),
    action("priority", "P", "Priority", on_board),
    action("builds-on", "b", "Builds on: the cards it waits for", on_board),
    action("testing", "t", "Testing on or off", on_board),
    action("comment", "C", "Add a comment", on_board),
    action("run", "R", "Run: start an agent on it", |t, ctx| on_board(t, ctx) && !ctx.data.working(&t.id)),
    action("stop", "S", "Stop the agent that works on it", |t, ctx| ctx.data.working(&t.id)),
    action("continue", "U", "Continue its stopped run, with a note", |t, ctx| !ctx.data.working(&t.id) && continuable(t, ctx).is_some()),
    action("clear-hold", "H", "Clear hold", |t, _| t.hold.is_some() && t.archived_at.is_none()),
    action("ok", "o", "OK: take off the hold that waits for your OK", |t, _| t.waits_for_your_ok() && t.archived_at.is_none()),
    action("archive", "x", "Archive (a card in Done)", |t, _| t.archived_at.is_none() && t.state_category == "done"),
    action("restore", "x", "Restore it to the bottom of Done", |t, _| t.archived_at.is_some()),
    action("changes", "c", "Its changes", |_, _| true),
    action("screenshots", "s", "Its screenshots", |_, _| true),
    action("files", "f", "Its files, its project's and its client's", |_, _| true),
    action("editor", "e", "Your editor in its worktree", |_, _| true),
    action("shell", "!", "Your shell in its worktree", |_, _| true),
    action("pr", "p", "Its pull request in the browser", |t, _| t.pr_url.is_some()),
];

/// The card is on the board (not archived): its fields can change.
fn on_board(t: &Task, _ctx: &Ctx) -> bool {
    t.archived_at.is_none()
}

/// The action whose key this is, for this card: the one that is the card's now (archive or restore on `x`), else the
/// first with that key (it says why it can't).
pub fn by_key(c: char, task: &Task, ctx: &Ctx) -> Option<&'static Action> {
    let mut keyed = ACTIONS.iter().filter(|a| a.key.chars().eq(std::iter::once(c)));
    let all: Vec<&'static Action> = keyed.by_ref().collect();
    all.iter().find(|a| (a.when)(task, ctx)).or(all.first()).copied()
}

pub fn named(name: &str) -> Option<&'static Action> {
    ACTIONS.iter().find(|a| a.name == name)
}

/// Does an action on a card: a write (with Hersir's sentence when it is refused), or what it asks first (a list to
/// pick from, the questions, your editor).
pub fn run(d: &Do, ctx: &Ctx) -> Reply {
    // an archived card picked from the archived ones: back to its Done column, whatever else is read
    if d.action == "restore" {
        return wrote(ctx.source.restore_task(&d.card), TASK);
    }
    let task = match ctx.source.get_task(&d.card) {
        Ok(t) => t,
        Err(e) => return Reply::Say(e.0),
    };
    let id = task.id.clone();
    let s = ctx.source;
    match (d.action, d.arg.clone()) {
        ("menu", _) => menu(&task, ctx),
        ("title", None) => Reply::Form(Box::new(title_form(&task))),
        ("title", Some(title)) => wrote(s.update_task(&id, json!({ "title": title })), TASK),
        ("description", _) => edit_text(&task, "descriptionMd", task.description_md.clone()),
        ("criteria", _) => edit_text(&task, "acceptanceMd", task.acceptance_md.clone().unwrap_or_default()),
        ("move", None) => pick_column(&task, ctx),
        ("move", Some(state)) => move_to(&task, &state, ctx),
        ("up", _) => shift(&task, true, ctx),
        ("down", _) => shift(&task, false, ctx),
        ("assign", None) => {
            let items = who(task.project_id.as_deref(), ctx);
            pick(&task, "assign", "Assignee", items, Some(task.assignee_id.clone().unwrap_or_default()))
        }
        ("assign", Some(who)) => wrote(s.update_task(&id, json!({ "assigneeId": who })), TASK),
        ("label", None) => labels(&task, task.labels.iter().map(|l| l.id.clone()).collect(), None, ctx),
        ("label", Some(label)) => toggle_label(&task, &label, d.taken.clone(), ctx),
        ("priority", None) => pick(&task, "priority", "Priority", priorities(), Some(task.priority.to_string())),
        ("priority", Some(p)) => wrote(s.update_task(&id, json!({ "priority": p.parse::<i64>().unwrap_or(0) })), TASK),
        ("builds-on", None) => builds_on(&task, None, ctx),
        ("builds-on", Some(on)) => toggle_builds_on(&task, &on, d.taken.as_deref(), ctx),
        ("testing", None) => pick(&task, "testing", "Testing", testing_items(), Some(if task.testing { "on" } else { "off" }.into())),
        ("testing", Some(v)) => wrote(s.update_task(&id, json!({ "testing": v == "on" })), TASK),
        ("comment", None) => Reply::Form(Box::new(comment_form(&task))),
        ("comment", Some(body)) => match s.add_comment(&id, &body) {
            Ok(_) => Reply::Wrote(COMMENTS),
            Err(e) => Reply::Say(e.0),
        },
        ("run", arg) => start(&task, arg, ctx),
        ("stop", _) => stop(&task, d.run.clone(), ctx),
        ("continue", arg) => resume(&task, d.run.clone(), arg, ctx),
        ("clear-hold", _) => clear_hold(&task, false, ctx),
        ("ok", _) => clear_hold(&task, true, ctx),
        ("archive", _) => wrote(s.archive_task(&id), TASK),
        (name @ ("changes" | "screenshots" | "files" | "editor" | "shell" | "pr"), _) => {
            Reply::Act(Act { view: "card", card: Some(id), command: name, arg: None })
        }
        _ => Reply::Ignored,
    }
}

/// A write's answer: what it changed loads again, or Hersir's sentence.
fn wrote(answer: crate::source::Answer<()>, tables: &'static [&'static str]) -> Reply {
    match answer {
        Ok(()) => Reply::Wrote(tables),
        Err(e) => Reply::Say(e.0),
    }
}

/// A list of the card's to pick from, in the command line; picking an item does `action` with its id.
fn pick(task: &Task, action: &'static str, title: &str, items: Vec<Item>, at: Option<String>) -> Reply {
    let card = task.id.clone();
    Reply::Pick(Box::new(Pick {
        title: format!("{title} · {}", task.identifier),
        prompt: format!(">card {action} "),
        finder: Finder::new(items),
        then: Box::new(move |it: &Item| Reply::Do(Do::new(card.clone(), action).arg(Some(it.id.clone())))),
        preview: Preview::None,
        at,
    }))
}

/// The actions menu (`a`, `>card edit`): every action of this card now, with its key; Enter does the one chosen.
pub fn menu(task: &Task, ctx: &Ctx) -> Reply {
    let items = ACTIONS.iter().filter(|a| (a.when)(task, ctx))
        .map(|a| Item::new(a.name, a.key, format!("{}  {}", text::pad(a.key, 2), a.what), "")).collect();
    let card = task.id.clone();
    Reply::Pick(Box::new(Pick {
        title: format!("{} actions", task.identifier),
        prompt: format!(">card edit {} ", task.identifier),
        finder: Finder::new(items),
        then: Box::new(move |it: &Item| match named(&it.id) {
            Some(a) => Reply::Do(Do::new(card.clone(), a.name)),
            None => Reply::Done,
        }),
        preview: Preview::None,
        at: None,
    }))
}

/// The title in a one-line box: Enter saves it (unchanged saves nothing).
fn title_form(task: &Task) -> Form {
    let (id, title) = (task.id.clone(), task.title.clone());
    let default = title.clone();
    let q = Question::new("title", "Title", move |_, _| Ask::Text { default: default.clone(), need: Some("Give the card a title."), editor: false });
    Form::new(format!("{} title", task.identifier), vec![q], "Save", "Enter saves · Esc changes nothing", Box::new(move |a: &Answers, ctx: &Ctx| {
        let new = a.text("title");
        if new == title {
            return Ok(Reply::Done);
        }
        ctx.source.update_task(&id, json!({ "title": new })).map(|_| Reply::Wrote(TASK)).map_err(|e| e.0)
    }))
}

/// A comment in a one-line box, or in your editor (Tab).
fn comment_form(task: &Task) -> Form {
    let id = task.id.clone();
    let q = Question::new("comment", "Comment", |_, _| Ask::Text { default: String::new(), need: Some("Write the comment first, or Tab for your editor."), editor: true });
    Form::new(format!("Comment on {}", task.identifier), vec![q], "Add", "Enter adds it · Esc adds nothing", Box::new(move |a: &Answers, ctx: &Ctx| {
        ctx.source.add_comment(&id, &a.text("comment")).map(|_| Reply::Wrote(COMMENTS)).map_err(|e| e.0)
    }))
}

/// The description or the acceptance criteria in your editor; closing it without a change saves nothing.
fn edit_text(task: &Task, field: &'static str, now: String) -> Reply {
    let id = task.id.clone();
    let before = now.clone();
    Reply::Write(Write {
        text: now,
        then: Box::new(move |saved: String, ctx: &Ctx| {
            if saved.trim_end() == before.trim_end() {
                return Reply::Done;
            }
            wrote(ctx.source.update_task(&id, json!({ field: saved.trim_end() })), TASK)
        }),
    })
}

/// The team a project's cards are on: its own, else the first team (as the window's `teamOfProject`).
pub fn team_of(project_id: Option<&str>, ctx: &Ctx) -> Option<Team> {
    let own = project_id.and_then(|p| ctx.data.project(p)).and_then(|p| p.team_id.clone());
    let id = own.or_else(|| ctx.data.teams.first().map(|t| t.id.clone()));
    ctx.source.get_team(id.as_deref()).ok()
}

/// A team's columns, in board order.
pub fn columns(team: &Team) -> Vec<Item> {
    team.columns().into_iter().map(|s| Item::new(s.id.clone(), s.name.clone(), s.name.clone(), "")).collect()
}

fn pick_column(task: &Task, ctx: &Ctx) -> Reply {
    let Some(team) = team_of(task.project_id.as_deref(), ctx) else { return Reply::Say("Couldn't load the card's team.".into()) };
    pick(task, "move", "Column", columns(&team), Some(task.state_id.clone()))
}

/// The open cards of a column, in board order.
fn column_cards<'a>(state_id: &str, ctx: &'a Ctx) -> Vec<&'a Task> {
    let mut cards: Vec<&Task> = ctx.data.tasks.iter().filter(|t| t.archived_at.is_none() && t.state_id == state_id).collect();
    cards.sort_by(|a, b| a.sort_key.cmp(&b.sort_key));
    cards
}

/// To the bottom of another column (as the window's Properties: after the last card there).
fn move_to(task: &Task, state_id: &str, ctx: &Ctx) -> Reply {
    if task.state_id == state_id {
        return Reply::Done;
    }
    let last = column_cards(state_id, ctx).into_iter().filter(|t| t.id != task.id).map(|t| t.sort_key.clone()).max();
    let key = gizai_core::sortkey::key_between(last.as_deref(), None);
    wrote(ctx.source.move_task(&task.id, state_id, &key), TASK)
}

/// Up or down a place in its column: a sort key between the cards around its new place (as the window's `keyForDrop`).
fn shift(task: &Task, up: bool, ctx: &Ctx) -> Reply {
    let cards = column_cards(&task.state_id, ctx);
    let Some(at) = cards.iter().position(|t| t.id == task.id) else { return Reply::Done };
    let (prev, next) = if up {
        if at == 0 {
            return Reply::Say(format!("{} is at the top of {} already.", task.identifier, task.state_name));
        }
        (at.checked_sub(2).map(|i| cards[i].sort_key.as_str()), Some(cards[at - 1].sort_key.as_str()))
    } else {
        if at + 1 >= cards.len() {
            return Reply::Say(format!("{} is at the bottom of {} already.", task.identifier, task.state_name));
        }
        (Some(cards[at + 1].sort_key.as_str()), cards.get(at + 2).map(|t| t.sort_key.as_str()))
    };
    let key = match (prev, next) {
        (Some(p), Some(n)) if p >= n => gizai_core::sortkey::key_between(Some(p), None),
        _ => gizai_core::sortkey::key_between(prev, next),
    };
    wrote(ctx.source.move_task(&task.id, &task.state_id, &key), TASK)
}

/// Who can have a card: Nobody, the people, then the agents of the card's team (paused ones say so).
pub fn who(project_id: Option<&str>, ctx: &Ctx) -> Vec<Item> {
    let mut items = vec![Item::new("", "nobody", "Nobody", "")];
    for p in ctx.source.list_users().unwrap_or_default() {
        items.push(Item::new(p.id.clone(), p.name.clone(), p.name.clone(), " · person"));
    }
    if let Some(team) = team_of(project_id, ctx) {
        for m in team.members.iter().filter(|m| m.kind == "agent" && m.status != "archived") {
            let extra = if m.status == "paused" { " · agent · paused" } else { " · agent" };
            items.push(Item::new(m.actor_id.clone(), m.name.clone(), m.name.clone(), extra));
        }
    }
    items
}

/// The window's priorities, Urgent first, then none.
pub fn priorities() -> Vec<Item> {
    [1, 2, 3, 4, 0].iter().map(|p| Item::new(p.to_string(), p.to_string(), priority_name(*p).unwrap_or("No priority"), "")).collect()
}

pub fn testing_items() -> Vec<Item> {
    vec![Item::new("on", "on", "On", " · the QA Agent tests it before Review"), Item::new("off", "off", "Off", " · straight to Review")]
}

/// The team's labels, a `✓` before the card's; the first row closes the list.
fn labels(task: &Task, taken: Vec<String>, at: Option<String>, ctx: &Ctx) -> Reply {
    let Some(team) = team_of(task.project_id.as_deref(), ctx) else { return Reply::Say("Couldn't load the card's team.".into()) };
    if team.labels.is_empty() {
        return Reply::Say("There are no labels yet: add them in the window.".into());
    }
    let items = team.labels.iter().map(|l| Item::new(l.id.clone(), l.name.clone(), l.name.clone(), "")).collect();
    toggles(task, "label", "Labels", items, &taken, at)
}

/// A list whose items the card has or doesn't (a `✓` before those it has): Enter on one takes it or leaves it, and the
/// list stays; its first row closes it.
fn toggles(task: &Task, action: &'static str, title: &str, items: Vec<Item>, taken: &[String], at: Option<String>) -> Reply {
    let names: Vec<String> = taken.iter().filter_map(|id| items.iter().find(|it| &it.id == id)).map(|it| it.key.clone()).collect();
    // only `Done` is matched: a name typed picks its item, not this row (which also comes after every match)
    let done = if names.is_empty() { ": none".to_string() } else { format!(": {}", names.join(" · ")) };
    let mut rows = vec![Item::new("", "", "Done", done)];
    rows.extend(items.into_iter().map(|it| {
        let mark = if taken.contains(&it.id) { "✓ " } else { "  " };
        Item::new(it.id.clone(), it.key.clone(), format!("{mark}{}", it.text), it.extra)
    }));
    let (card, taken) = (task.id.clone(), taken.to_vec());
    Reply::Pick(Box::new(Pick {
        title: format!("{title} · {}", task.identifier),
        prompt: format!(">card {action} "),
        finder: Finder::new(rows).first_last_when_typed(),
        then: Box::new(move |it: &Item| {
            if it.id.is_empty() {
                Reply::Done
            } else {
                Reply::Do(Do::new(card.clone(), action).arg(Some(it.id.clone())).taken(taken.clone()))
            }
        }),
        preview: Preview::None,
        at: at.or(Some(String::new())),
    }))
}

/// Takes or leaves `label`: from the labels the list showed (`taken`), else the card's; sends every label of the card,
/// as the window's setTaskLabels.
fn toggle_label(task: &Task, label: &str, taken: Option<Vec<String>>, ctx: &Ctx) -> Reply {
    let mut ids: Vec<String> = taken.unwrap_or_else(|| task.labels.iter().map(|l| l.id.clone()).collect());
    match ids.iter().position(|x| x == label) {
        Some(i) => {
            ids.remove(i);
        }
        None => ids.push(label.to_string()),
    }
    match ctx.source.set_task_labels(&task.id, &ids) {
        Ok(()) => Reply::All(vec![Reply::Wrote(TASK), labels(task, ids, Some(label.to_string()), ctx)]),
        Err(e) => Reply::Say(e.0),
    }
}

/// The cards it can build on (every open card but itself, and those it builds on already), a `✓` before those it
/// builds on.
fn builds_on(task: &Task, at: Option<String>, ctx: &Ctx) -> Reply {
    let now = match ctx.source.get_builds_on(&task.id) {
        Ok(b) => b.builds_on,
        Err(e) => return Reply::Say(e.0),
    };
    let mut items: Vec<Item> = commands::cards(ctx.data).into_iter().filter(|it| it.id != task.id).collect();
    for l in &now {
        if !items.iter().any(|it| it.id == l.id) {
            items.push(Item::new(l.id.clone(), l.identifier.clone(), format!("{}  {}", l.identifier, l.title), format!(" · {}", if l.merged { "merged" } else { &l.column })));
        }
    }
    let taken: Vec<String> = now.iter().map(|l| l.id.clone()).collect();
    toggles(task, "builds-on", "Builds on", items, &taken, at)
}

/// Leaves `on` when the card builds on it (as the list showed, `taken`, else as Hersir says), else takes it.
fn toggle_builds_on(task: &Task, on: &str, taken: Option<&[String]>, ctx: &Ctx) -> Reply {
    let has = match taken {
        Some(taken) => taken.iter().any(|id| id == on),
        None => ctx.source.get_builds_on(&task.id).map(|b| b.builds_on.iter().any(|l| l.id == on)).unwrap_or(false),
    };
    let done = if has { ctx.source.remove_builds_on(&task.id, on) } else { ctx.source.add_builds_on(&task.id, on) };
    match done {
        Ok(()) => Reply::All(vec![Reply::Wrote(TASK), builds_on(task, Some(on.to_string()), ctx)]),
        Err(e) => Reply::Say(e.0),
    }
}

/// The agents Run can start on the card: its team's active agents (a paused one isn't offered), the suggested one first
/// (`suggest_agent`: the assigned agent, else the first agent on its column).
pub fn run_agents(task_id: Option<&str>, project_id: Option<&str>, ctx: &Ctx) -> Vec<Item> {
    let Some(team) = team_of(project_id, ctx) else { return Vec::new() };
    let suggested = task_id.and_then(|id| ctx.source.suggest_agent(id).ok().flatten());
    let assignee = task_id.and_then(|id| ctx.data.tasks.iter().find(|t| t.id == id)).and_then(|t| t.assignee_id.clone());
    let mut agents: Vec<&crate::model::Member> = team.members.iter().filter(|m| m.kind == "agent" && m.status == "active").collect();
    if let Some(s) = &suggested
        && let Some(i) = agents.iter().position(|m| &m.actor_id == s)
    {
        let first = agents.remove(i);
        agents.insert(0, first);
    }
    agents.into_iter().map(|m| {
        let extra = match &suggested {
            Some(s) if *s == m.actor_id && assignee.as_deref() == Some(s) => " · suggested: assigned",
            Some(s) if *s == m.actor_id => " · suggested: on the column",
            _ => "",
        };
        Item::new(m.actor_id.clone(), m.name.clone(), m.name.clone(), extra)
    }).collect()
}

/// Run: the agent picked (the suggested one first), on a card that isn't on hold and has no agent at work.
fn start(task: &Task, agent: Option<String>, ctx: &Ctx) -> Reply {
    if ctx.data.working(&task.id) {
        return Reply::Say(format!("An agent works on {} now: S stops it.", task.identifier));
    }
    if task.hold.is_some() {
        return Reply::Say(format!("{} is on hold: clear the hold to run an agent.", task.identifier));
    }
    match agent {
        None => {
            let items = run_agents(Some(&task.id), task.project_id.as_deref(), ctx);
            if items.is_empty() {
                return Reply::Say("No agent can run it: its team has no active agent.".into());
            }
            pick(task, "run", "Run", items, None)
        }
        Some(agent) => match ctx.source.start_run(&task.id, Some(&agent)) {
            Ok(_) => Reply::Wrote(RUNS),
            Err(e) => Reply::Say(e.0),
        },
    }
}

/// Stop: the run given (from its log, or selected on the card) while it works, else the card's live run.
fn stop(task: &Task, run: Option<String>, ctx: &Ctx) -> Reply {
    let live = ctx.data.live.iter().find(|r| r.task_id == task.id).map(|r| r.run_id.clone());
    if let Some(run) = run {
        if live.as_deref() != Some(run.as_str()) {
            return Reply::Say("This run isn't working now.".into());
        }
        return wrote(ctx.source.stop_run(&run), RUNS);
    }
    match live {
        Some(run) => wrote(ctx.source.stop_run(&run), RUNS),
        None => Reply::Say(format!("No agent works on {} now.", task.identifier)),
    }
}

/// The run Continue picks up: the card's latest run, when it stopped part-way after doing some work (the window's
/// `canContinue`).
fn continuable(task: &Task, ctx: &Ctx) -> Option<Run> {
    let mut runs = ctx.source.list_runs(&task.id).ok()?;
    runs.sort_by(|a, b| b.created_at.cmp(&a.created_at).then_with(|| b.id.cmp(&a.id)));
    runs.into_iter().next().filter(can_continue)
}

/// A run that stopped part-way after doing some work: Continue resumes its session in its worktree.
pub fn can_continue(r: &Run) -> bool {
    let stopped = matches!(r.status.as_str(), "timed_out" | "failed" | "cancelled") || (r.status == "succeeded" && r.outcome.as_deref() == Some("no_result"));
    stopped && r.session_id.is_some() && r.worktree_path.is_some() && r.cost_usd_micros > 0
}

/// Continue: the run given (else the card's latest) with a note; without one it asks for it (Enter with none continues
/// without).
fn resume(task: &Task, run: Option<String>, note: Option<String>, ctx: &Ctx) -> Reply {
    if ctx.data.working(&task.id) {
        return Reply::Say(format!("An agent works on {} now.", task.identifier));
    }
    let run = match run {
        Some(id) => ctx.source.list_runs(&task.id).ok().and_then(|rs| rs.into_iter().find(|r| r.id == id)).filter(can_continue),
        None => continuable(task, ctx),
    };
    let Some(run) = run else {
        return Reply::Say("No stopped run to continue: R runs an agent.".into());
    };
    match note {
        Some(note) => match ctx.source.continue_run(&run.id, Some(&note)) {
            Ok(_) => Reply::Wrote(RUNS),
            Err(e) => Reply::Say(e.0),
        },
        None => {
            let label = "Note";
            let q = Question::new("note", label, |_, _| Ask::Text { default: String::new(), need: None, editor: false });
            let run_id = run.id.clone();
            let title = format!("Continue {}'s run · a note (optional)", run.agent_name);
            Reply::Form(Box::new(Form::new(title, vec![q], "Continue", "Enter continues · Esc doesn't", Box::new(move |a: &Answers, ctx: &Ctx| {
                let note = a.text("note");
                ctx.source.continue_run(&run_id, Some(&note)).map(|_| Reply::Wrote(RUNS)).map_err(|e| e.0)
            }))))
        }
    }
}

/// Clear hold, or OK on a card that waits for your OK (the window's `updateTask(id, { hold: "" })`).
fn clear_hold(task: &Task, ok: bool, ctx: &Ctx) -> Reply {
    let name = &task.identifier;
    if task.hold.is_none() {
        return Reply::Say(format!("{name} isn't on hold."));
    }
    if ok && !task.waits_for_your_ok() {
        return Reply::Say(format!("{name} doesn't wait for your OK: H clears its hold."));
    }
    wrote(ctx.source.clear_hold(&task.id), TASK)
}

/// `>card archive-done`: every card in the Done columns of the board's team (of its project, when it shows one), after
/// you say yes to how many.
pub fn archive_done(ctx: &Ctx, about: &About) -> Reply {
    let team = ctx.source.get_team(about.team.as_deref()).ok();
    let done: Vec<String> = team.iter().flat_map(|t| t.states.iter()).filter(|s| s.category == "done").map(|s| s.id.clone()).collect();
    let ids: Vec<String> = ctx.data.tasks.iter()
        .filter(|t| t.archived_at.is_none() && done.contains(&t.state_id))
        .filter(|t| about.project.is_none() || t.project_id == about.project)
        .map(|t| t.id.clone()).collect();
    let question = match ids.len() {
        0 => return Reply::Say("There are no cards in Done.".into()),
        1 => "Archive the card in Done?".to_string(),
        n => format!("Archive the {n} cards in Done?"),
    };
    let keys = if ids.len() == 1 { "Enter archives it · Esc keeps it" } else { "Enter archives them · Esc keeps them" };
    Reply::Form(Box::new(Form::confirm(question, keys, Box::new(move |_: &Answers, ctx: &Ctx| {
        let r = ctx.source.archive_tasks(&ids).map_err(|e| e.0)?;
        if r.skipped.is_empty() {
            return Ok(Reply::Wrote(TASK));
        }
        let why: Vec<String> = r.skipped.iter().map(|s| format!("{}: {}", s.identifier, s.reason)).collect();
        Ok(Reply::All(vec![Reply::Wrote(TASK), Reply::Say(format!("Archived {} of {}. Not archived: {}", r.done.len(), ids.len(), why.join("; ")))]))
    }))))
}

/// `>card restore` away from an archived card: the archived cards, the most recently archived first; Enter restores
/// the one chosen.
pub fn pick_archived(ctx: &Ctx) -> Reply {
    let cards = match ctx.source.list_archived_tasks() {
        Ok(c) => c,
        Err(e) => return Reply::Say(e.0),
    };
    if cards.is_empty() {
        return Reply::Say("There are no archived cards.".into());
    }
    let now = ctx.data.now;
    let items = cards.iter().map(|t| {
        let when = t.archived_at.map(|at| format!(" · archived {}", text::ago(at, now))).unwrap_or_default();
        Item::new(t.id.clone(), t.identifier.clone(), format!("{}  {}", t.identifier, t.title), when)
    }).collect();
    Reply::Pick(Box::new(Pick {
        title: "Archived cards".into(),
        prompt: ">card restore ".into(),
        finder: Finder::new(items),
        then: Box::new(|it: &Item| Reply::Do(Do::new(it.id.clone(), "restore"))),
        preview: Preview::None,
        at: None,
    }))
}

/// A card to act on, when none is in view: the fuzzy finder over the open cards; picking one does `action` on it.
pub fn pick_card(action: &'static str, arg: Option<String>, ctx: &Ctx) -> Reply {
    Reply::Pick(Box::new(Pick {
        title: "Card".into(),
        prompt: format!(">card {action} "),
        finder: Finder::new(commands::cards(ctx.data)),
        then: Box::new(move |it: &Item| Reply::Do(Do::new(it.id.clone(), action).arg(arg.clone()))),
        preview: Preview::Cards,
        at: None,
    }))
}

/// `>card add`: the questions for a new card, one at a time, each with its default: the project (the one the board
/// shows first), the title, the column (the team's first), the assignee (the agent a Run would start there first, or
/// nobody), labels, priority, testing (on), the description and the acceptance criteria (Enter skips them, `e` writes
/// them in your editor). Then the summary: Enter makes the card and opens it.
pub fn new_card(about: &About) -> Form {
    let board_project = about.project.clone();
    let board_team = about.team.clone();
    let project = Question::new("project", "Project", move |_, ctx: &Ctx| {
        let open: Vec<&gizai_core::model::Project> = ctx.data.projects.iter().filter(|p| p.status != "archived" && p.status != "done").collect();
        let first_of_team = open.iter().find(|p| board_team.is_some() && p.team_id == board_team).map(|p| p.id.clone());
        let default = board_project.clone().filter(|id| open.iter().any(|p| &p.id == id)).or(first_of_team).or_else(|| open.first().map(|p| p.id.clone()));
        let items = commands::projects(ctx.data).into_iter().filter(|it| open.iter().any(|p| p.id == it.id)).collect();
        Ask::One { items, default, preview: Preview::None }
    });
    let title = Question::new("title", "Title", |_, _| Ask::Text { default: String::new(), need: Some("Give the card a title."), editor: false });
    let column = Question::new("column", "Column", |a: &Answers, ctx: &Ctx| {
        let items = team_of(a.one("project").as_deref(), ctx).map(|t| columns(&t)).unwrap_or_default();
        let default = items.first().map(|it| it.id.clone());
        Ask::One { items, default, preview: Preview::None }
    });
    let assignee = Question::new("assignee", "Assignee", |a: &Answers, ctx: &Ctx| {
        let project = a.one("project");
        let items = who(project.as_deref(), ctx);
        // the agent a Run would start: the first active agent on its column (suggest_agent for a card with no assignee)
        let team = team_of(project.as_deref(), ctx);
        let column = a.one("column");
        let default = team.as_ref().and_then(|t| {
            let state = t.states.iter().find(|s| Some(&s.id) == column.as_ref())?;
            state.agent_ids.iter().find(|id| t.member(id).is_some_and(|m| m.status == "active")).cloned()
        });
        Ask::One { items, default: default.or(Some(String::new())), preview: Preview::None }
    });
    let labels = Question::new("labels", "Labels", |a: &Answers, ctx: &Ctx| {
        let items = team_of(a.one("project").as_deref(), ctx)
            .map(|t| t.labels.iter().map(|l| Item::new(l.id.clone(), l.name.clone(), l.name.clone(), "")).collect()).unwrap_or_default();
        Ask::Many { items, default: Vec::new() }
    });
    let priority = Question::new("priority", "Priority", |_, _| Ask::One { items: priorities(), default: Some("0".into()), preview: Preview::None });
    let testing = Question::new("testing", "Testing", |_, _| Ask::One { items: testing_items(), default: Some("on".into()), preview: Preview::None });
    let description = Question::new("description", "Description", |_, _| Ask::Long { default: String::new() });
    let acceptance = Question::new("acceptance", "Acceptance", |_, _| Ask::Long { default: String::new() });
    let questions = vec![project, title, column, assignee, labels, priority, testing, description, acceptance];
    Form::new("New card", questions, "Make the card", "Enter makes the card · Esc makes nothing · ↓ change an answer",
        Box::new(|a: &Answers, ctx: &Ctx| {
            let Some(project) = a.one("project") else { return Err("Pick a project.".into()) };
            let title = a.text("title");
            if title.trim().is_empty() {
                return Err("Give the card a title.".into());
            }
            let acceptance = a.text("acceptance");
            let input: Value = json!({
                "projectId": project,
                "title": title.trim(),
                "stateId": a.one("column"),
                "assigneeId": a.one("assignee"),
                "labelIds": a.many("labels"),
                "priority": a.one("priority").and_then(|p| p.parse::<i64>().ok()).unwrap_or(0),
                "testing": a.one("testing").as_deref() != Some("off"),
                "descriptionMd": a.text("description"),
                "acceptanceMd": if acceptance.trim().is_empty() { Value::Null } else { Value::String(acceptance) },
            });
            let id = ctx.source.create_task(input).map_err(|e| e.0)?;
            Ok(Reply::All(vec![Reply::Wrote(TASK), Reply::Open(crate::views::Route::item("card", id))]))
        }))
}
