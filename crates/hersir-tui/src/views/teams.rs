//! Team (GA-414): a team's columns in the board's order, as the window's Team page sets them up: each with its agents,
//! Auto or Manual, and its next column (Review's: where merged cards go). It shows the board's team; `t` switches team
//! (with more than one).
//!
//! On the selected column: Enter or `a` lists the team's agents to take on or off it, `m` switches Auto and Manual, `n`
//! picks its next column, `r` renames it. Backlog, Review, Done and Cancelled take no agents and are never Auto, as in
//! the window; Hersir refuses Auto without a next column, and its sentence shows.
use super::{About, Act, Ctx, Reply, Route, View, ViewInfo};
use crate::cmdline::{Pick, Preview};
use crate::commands::Command;
use crate::finder::{Finder, Item};
use crate::keys::{KeyHelp, help, is};
use crate::live::Changed;
use crate::manage::{self, takes_agents};
use crate::model::Team;
use crate::source::Commands;
use crate::table::{self, Col, Out, Rows, col, grows};
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseEvent};
use ratatui::layout::Rect;

pub const INFO: ViewInfo = ViewInfo { name: "teams", title: "Team", keys: KEYS, commands: COMMANDS, open };

const KEYS: &[KeyHelp] = &[
    help("↑ ↓  j k", "The column above, below"),
    help("Enter  a", "The column's agents: take one on or off"),
    help("m", "Auto or Manual"),
    help("n", "Its next column"),
    help("r", "Rename the column"),
    help("t", "Switch team (when there are more)"),
    help("Esc", "Back"),
];

const COMMANDS: &[Command] = &[Command {
    words: "team columns",
    arg: None,
    what: "The team's columns: their agents, Auto or Manual, next column",
    run: |call, _| Reply::Act(Act { view: "teams", card: None, command: "show", arg: call.about.team.clone() }),
}];

const COLS: &[Col] = &[grows("Column"), col("Mode", 5), col("Next", 4), col("Agents", 6)];

fn open(route: &Route, ctx: &Ctx) -> Box<dyn View> {
    let mut v = Teams { team_id: route.id.clone(), team: Err(String::new()), rows: Rows::default() };
    v.load(ctx);
    Box::new(v)
}

pub struct Teams {
    /// The team asked for (None: the first one).
    team_id: Option<String>,
    team: Result<Team, String>,
    rows: Rows,
}

impl Teams {
    fn load(&mut self, ctx: &Ctx) {
        self.team = ctx.source.get_team(self.team_id.as_deref()).map_err(|e| e.0);
        if let Ok(team) = &self.team {
            self.rows.set_order(team.columns().iter().map(|s| s.id.clone()).collect());
        }
    }

    fn selected(&self) -> Option<String> {
        self.rows.selected.clone()
    }

    /// `t`: the teams to switch to, this one selected.
    fn switch(&self, ctx: &Ctx) -> Reply {
        if ctx.data.teams.len() < 2 {
            return Reply::Say("There is one team.".into());
        }
        let items = ctx.data.teams.iter().map(|t| Item::new(t.id.clone(), t.name.clone(), t.name.clone(), "")).collect();
        Reply::Pick(Box::new(Pick {
            title: "Team".into(),
            prompt: ">team columns ".into(),
            finder: Finder::new(items),
            then: Box::new(|it: &Item| Reply::Act(Act { view: "teams", card: None, command: "show", arg: Some(it.id.clone()) })),
            preview: Preview::None,
            at: self.team.as_ref().ok().map(|t| t.id.clone()),
        }))
    }

    fn agents(&self, at: Option<String>) -> Reply {
        match (&self.team, self.selected()) {
            (Ok(team), Some(state)) => manage::column_agents(team, &state, at),
            _ => Reply::Done,
        }
    }
}

impl View for Teams {
    fn info(&self) -> &'static ViewInfo {
        &INFO
    }

    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        if changed.read("get_team") {
            self.load(ctx);
        }
    }

    fn command(&mut self, name: &str, arg: Option<&str>, ctx: &Ctx) -> Reply {
        match name {
            "show" => {
                if let Some(id) = arg
                    && self.team.as_ref().map(|t| t.id != id).unwrap_or(true)
                {
                    self.team_id = Some(id.to_string());
                    self.rows = Rows::default();
                    self.load(ctx);
                }
                Reply::Done
            }
            "column-agent" => manage::toggle_agent(arg.unwrap_or_default(), ctx),
            "column-next" => manage::set_next(arg.unwrap_or_default(), ctx),
            _ => Reply::Ignored,
        }
    }

    fn key(&mut self, k: KeyEvent, ctx: &Ctx) -> Reply {
        if k.code == KeyCode::Esc {
            return Reply::Back;
        }
        if is(&k, 't') {
            return self.switch(ctx);
        }
        let Ok(team) = &self.team else { return Reply::Ignored };
        let state = self.selected().and_then(|id| team.states.iter().find(|s| s.id == id).cloned());
        if is(&k, 'a') {
            return self.agents(None);
        }
        if is(&k, 'm') {
            let Some(s) = state else { return Reply::Done };
            if !takes_agents(&s.category) {
                return Reply::Say(format!("{} is never Auto: no agent works on its cards.", s.name));
            }
            return manage::set_auto(&s.id, !s.auto, ctx);
        }
        if is(&k, 'n') {
            return match state {
                Some(s) => manage::pick_next(team, &s.id),
                None => Reply::Done,
            };
        }
        if is(&k, 'r') {
            return match state {
                Some(s) => manage::rename_column(team, &s.id),
                None => Reply::Done,
            };
        }
        match self.rows.key(&k) {
            Out::Open(_) => self.agents(None),
            Out::Moved => Reply::Done,
            Out::Ignored => Reply::Ignored,
        }
    }

    fn mouse(&mut self, m: MouseEvent, _ctx: &Ctx) -> Reply {
        match self.rows.mouse(&m) {
            Out::Open(_) => self.agents(None),
            Out::Moved => Reply::Done,
            Out::Ignored => Reply::Ignored,
        }
    }

    fn draw(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx) {
        let t = ctx.theme;
        let team = match &self.team {
            Ok(team) => team,
            Err(e) => {
                let head = table::header("Team", "", ctx.focused, t);
                table::draw_list(f, area, &mut self.rows, head, COLS, Vec::new(), &format!("Couldn't load the team: {e}"), ctx.focused, t);
                return;
            }
        };
        let columns = team.columns();
        let after = if ctx.data.teams.len() > 1 { format!("{} · {} columns · t switches team", team.name, columns.len()) } else { format!("{} · {} columns", team.name, columns.len()) };
        let head = table::header("Team", &after, ctx.focused, t);
        let name_of = |id: &Option<String>| id.as_ref().and_then(|id| team.states.iter().find(|s| &s.id == id)).map(|s| s.name.clone());
        let items = columns.iter().map(|s| {
            let takes = takes_agents(&s.category);
            let mode = if !takes { ("—".to_string(), t.faint()) } else if s.auto { ("Auto".to_string(), t.text()) } else { ("Manual".to_string(), t.dim()) };
            let next = match (name_of(&s.next_state_id), takes || s.category == "review") {
                (_, false) => ("—".to_string(), t.faint()),
                (Some(n), true) => (if s.category == "review" { format!("Merged: {n}") } else { n }, t.text()),
                (None, true) => ("None".to_string(), t.faint()),
            };
            let agents = if !takes {
                ("—".to_string(), t.faint())
            } else {
                let names: Vec<String> = s.agent_ids.iter().filter_map(|id| team.member(id)).map(|m| m.name.clone()).collect();
                if names.is_empty() { ("None".to_string(), t.faint()) } else { (names.join(", "), t.text()) }
            };
            (s.id.clone(), vec![(s.name.clone(), t.text()), mode, next, agents])
        }).collect();
        table::draw_list(f, area, &mut self.rows, head, COLS, items, "No columns.", ctx.focused, t);
    }

    fn about(&self) -> About {
        About { team: self.team.as_ref().ok().map(|t| t.id.clone()), ..About::default() }
    }
}
