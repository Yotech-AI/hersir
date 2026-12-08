//! Agents (GA-414): every agent on every team, a row each: its name, role, status, team (with more than one), the
//! columns it is on, its model, the card it works on now (teal: at work), what it spent this month and its monthly
//! budget. Enter opens the selected agent's page; `n` adds an agent from a role (`>agent add`), `e` changes the selected
//! one (`>agent edit`), `p` pauses or resumes it.
//!
//! The agents come from each team (`get_team`), this month's spend from the Usage page's (`usage_summary`).
use super::{About, Ask, Ctx, Reply, Route, View, ViewInfo};
use crate::cmdline::Preview;
use crate::commands::{Arg, Call, Command};
use crate::finder::Item;
use crate::keys::{KeyHelp, help, is};
use crate::live::Changed;
use crate::manage::{self, cap, role_label};
use crate::model::Member;
use crate::source::Commands;
use crate::table::{self, Col, Out, Rows, col, grows, number};
use crate::text;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseEvent};
use ratatui::layout::Rect;
use std::collections::HashMap;

pub const INFO: ViewInfo = ViewInfo { name: "agents", title: "Agents", keys: KEYS, commands: COMMANDS, open };

const KEYS: &[KeyHelp] = &[
    help("↑ ↓  j k", "The agent above, below"),
    help("Enter", "Open the selected agent: settings, instructions, runs"),
    help("n", "New agent from a role (>agent add)"),
    help("e", "Change the selected agent (>agent edit)"),
    help("p", "Pause or resume the selected agent"),
    help("Esc", "Back"),
];

/// Every agent, by name.
pub const AGENT: Arg = Arg { name: "agent", title: "Agent", items: |ctx, _| items(ctx), preview: Preview::None, free: false };

const COMMANDS: &[Command] = &[
    Command { words: "agent", arg: Some(&AGENT), what: "An agent's page (without one: the Agents list)", run: page },
    Command { words: "agent add", arg: None, what: "A new agent from a role, with the role's instructions", run: |call, ctx| Reply::Form(Box::new(manage::agent_add(&call.about, ctx))) },
    Command { words: "agent edit", arg: Some(&AGENT), what: "Change an agent's settings: the one in view, else pick one", run: |call, ctx| with_agent(call, "agent edit", |id| manage::agent_edit(id, ctx)) },
    Command { words: "agent pause", arg: Some(&AGENT), what: "Pause an agent: it starts no new run", run: |call, ctx| with_agent(call, "agent pause", |id| manage::pause(id, true, ctx)) },
    Command { words: "agent resume", arg: Some(&AGENT), what: "Resume a paused agent", run: |call, ctx| with_agent(call, "agent resume", |id| manage::pause(id, false, ctx)) },
];

fn page(call: &Call, _: &Ctx) -> Reply {
    match &call.arg {
        Some(id) => Reply::Open(Route::item("agent", id.clone())),
        None => Reply::Go("agents"),
    }
}

/// The agent named, else the one in view, else it asks.
fn with_agent(call: &Call, command: &'static str, then: impl Fn(&str) -> Reply) -> Reply {
    match call.arg.clone().or_else(|| call.about.agent.clone()) {
        Some(id) => then(&id),
        None => Reply::Ask(Ask::new(command)),
    }
}

/// An agent and the team it is on.
#[derive(Clone)]
pub struct OnTeam {
    pub member: Member,
    pub team: String,
    /// The columns it is on, in the board's order.
    pub columns: Vec<String>,
}

/// Every agent (archived ones left out) on every team, by name.
pub fn all_agents(ctx: &Ctx) -> Result<Vec<OnTeam>, String> {
    let mut out: Vec<OnTeam> = Vec::new();
    let ids: Vec<Option<String>> = if ctx.data.teams.is_empty() { vec![None] } else { ctx.data.teams.iter().map(|t| Some(t.id.clone())).collect() };
    for id in ids {
        let team = ctx.source.get_team(id.as_deref()).map_err(|e| e.0)?;
        for m in team.members.iter().filter(|m| m.kind == "agent" && m.status != "archived") {
            if out.iter().any(|o| o.member.actor_id == m.actor_id) {
                continue;
            }
            let columns = team.columns().iter().filter(|s| s.agent_ids.contains(&m.actor_id)).map(|s| s.name.clone()).collect();
            out.push(OnTeam { member: m.clone(), team: team.name.clone(), columns });
        }
    }
    out.sort_by_key(|o| o.member.name.to_lowercase());
    Ok(out)
}

fn items(ctx: &Ctx) -> Vec<Item> {
    all_agents(ctx).unwrap_or_default().into_iter().map(|o| {
        let extra = format!(" · {}{}", role_label(&o.member.role_key), if o.member.status == "paused" { " · paused" } else { "" });
        Item::new(o.member.actor_id.clone(), o.member.name.clone(), o.member.name, extra)
    }).collect()
}

/// The cards an agent works on now (their ids), from the runs at work.
pub fn working(agent_id: &str, ctx: &Ctx) -> Vec<String> {
    ctx.data.live.iter().filter(|r| r.agent_id == agent_id).map(|r| ctx.data.tasks.iter().find(|t| t.id == r.task_id).map(|t| t.identifier.clone()).unwrap_or_else(|| "a card".into())).collect()
}

/// What each agent's runs cost this month (UTC), by its id.
pub fn spend(ctx: &Ctx) -> Result<HashMap<String, i64>, String> {
    ctx.source.usage_summary("month").map(|u| u.agents.into_iter().map(|a| (a.agent_id, a.totals.cost_usd_micros)).collect()).map_err(|e| e.0)
}

const COLS: &[Col] = &[grows("Agent"), col("Role", 8), col("Status", 7), col("Team", 3), col("Columns", 4), col("Model", 2), col("Working on", 9), number("This month", 6), number("Budget", 5)];

fn open(_route: &Route, ctx: &Ctx) -> Box<dyn View> {
    let mut v = Agents { agents: Ok(Vec::new()), spend: Ok(HashMap::new()), rows: Rows::default() };
    v.load(ctx);
    Box::new(v)
}

pub struct Agents {
    agents: Result<Vec<OnTeam>, String>,
    spend: Result<HashMap<String, i64>, String>,
    rows: Rows,
}

impl Agents {
    fn load(&mut self, ctx: &Ctx) {
        self.agents = all_agents(ctx);
        self.spend = spend(ctx);
        if let Ok(a) = &self.agents {
            self.rows.set_order(a.iter().map(|o| o.member.actor_id.clone()).collect());
        }
    }

    fn selected(&self) -> Option<&OnTeam> {
        let id = self.rows.selected.as_ref()?;
        self.agents.as_ref().ok()?.iter().find(|o| &o.member.actor_id == id)
    }
}

impl View for Agents {
    fn info(&self) -> &'static ViewInfo {
        &INFO
    }

    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        if changed.read("get_team") || changed.read("usage_summary") {
            self.load(ctx);
        }
    }

    fn key(&mut self, k: KeyEvent, ctx: &Ctx) -> Reply {
        if k.code == KeyCode::Esc {
            return Reply::Back;
        }
        if is(&k, 'n') {
            return Reply::Form(Box::new(manage::agent_add(&About::default(), ctx)));
        }
        if is(&k, 'e') || is(&k, 'p') {
            let Some(o) = self.selected() else { return Reply::Say("No agent selected.".into()) };
            return if is(&k, 'e') { manage::agent_edit(&o.member.actor_id, ctx) } else { manage::pause(&o.member.actor_id, o.member.status != "paused", ctx) };
        }
        match self.rows.key(&k) {
            Out::Open(id) => Reply::Open(Route::item("agent", id)),
            Out::Moved => Reply::Done,
            Out::Ignored => Reply::Ignored,
        }
    }

    fn mouse(&mut self, m: MouseEvent, _ctx: &Ctx) -> Reply {
        match self.rows.mouse(&m) {
            Out::Open(id) => Reply::Open(Route::item("agent", id)),
            Out::Moved => Reply::Done,
            Out::Ignored => Reply::Ignored,
        }
    }

    fn draw(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx) {
        let t = ctx.theme;
        let several = ctx.data.teams.len() > 1;
        let cols: Vec<Col> = COLS.iter().copied().filter(|c| several || c.title != "Team").collect();
        let (agents, empty) = match &self.agents {
            Ok(a) => (a.as_slice(), "No agents yet: n adds one from a role.".to_string()),
            Err(e) => (&[][..], format!("Couldn't load the agents: {e}")),
        };
        let at_work = agents.iter().filter(|o| !working(&o.member.actor_id, ctx).is_empty()).count();
        let mut after = format!("{}", agents.len());
        if at_work > 0 {
            after.push_str(&format!(" · {at_work} at work"));
        }
        if let Err(e) = &self.spend {
            after.push_str(&format!(" · this month's spend couldn't load: {e}"));
        }
        let head = table::header("Agents", &after, ctx.focused, t);
        let items = agents.iter().map(|o| {
            let m = &o.member;
            let status = if m.status == "paused" { ("Paused".to_string(), t.dim()) } else { (cap(&m.status), t.text()) };
            let columns = if o.columns.is_empty() { ("None".to_string(), t.faint()) } else { (o.columns.join(", "), t.dim()) };
            let model = match m.model.as_deref().filter(|s| !s.is_empty()) {
                Some(x) => (x.to_string(), t.dim()),
                None => ("Default".to_string(), t.faint()),
            };
            let now = working(&m.actor_id, ctx);
            let work = if now.is_empty() { ("—".to_string(), t.faint()) } else { (format!("● {}", now.join(", ")), t.live()) };
            let spent = self.spend.as_ref().ok().map(|s| s.get(&m.actor_id).copied().unwrap_or(0));
            let spent = match spent {
                Some(v) => (text::cost(v), if v > 0 { t.text() } else { t.faint() }),
                None => ("—".to_string(), t.faint()),
            };
            let budget = match m.budget_usd_micros {
                Some(b) => (format!("${}", manage::dollars(Some(b))), t.dim()),
                None => ("—".to_string(), t.faint()),
            };
            let mut cells = vec![(m.name.clone(), t.text()), (role_label(&m.role_key), t.dim()), status];
            if several {
                cells.push((o.team.clone(), t.dim()));
            }
            cells.extend([columns, model, work, spent, budget]);
            (m.actor_id.clone(), cells)
        }).collect();
        table::draw_list(f, area, &mut self.rows, head, &cols, items, &empty, ctx.focused, t);
    }

    fn about(&self) -> About {
        About { agent: self.rows.selected.clone(), ..About::default() }
    }
}
