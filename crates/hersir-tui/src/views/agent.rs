//! An agent's page (GA-414), as the window's agent page: its name, role, status and team (teal while it works on a
//! card); its settings (Runs on, model, effort, cards at once, its budget and this month's spend, its permission mode
//! with what that allows, its allowed commands, the columns it is on); its instructions; its recent runs.
//!
//! Enter opens the selected run in the run view (a run on a card; a board check or a chat has none). `e` changes its
//! settings (the window's agent form, on its summary), `d` writes its instructions in your editor, `p` pauses or resumes
//! it.
use super::agents::{all_agents, spend, working};
use super::{About, Ctx, Reply, Route, View, ViewInfo};
use crate::keys::{KeyHelp, help, is};
use crate::live::Changed;
use crate::manage::{self, cap, role_label};
use crate::model::{Cli, Member};
use crate::source::Commands;
use crate::table::{self, Out, Rows, Shown, field, heading};
use crate::text::{self, cut_line};
use gizai_core::model::Run;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseEvent};
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};

pub const INFO: ViewInfo = ViewInfo { name: "agent", title: "Agent", keys: KEYS, commands: &[], open };

const KEYS: &[KeyHelp] = &[
    help("↑ ↓  j k", "The run above, below"),
    help("Enter", "Open the selected run's log"),
    help("e", "Change its settings (>agent edit)"),
    help("d", "Write its instructions in your editor"),
    help("p", "Pause or resume it"),
    help("Esc", "Back"),
];

/// How many of its latest runs it shows.
const RUNS: i64 = 30;

fn open(route: &Route, ctx: &Ctx) -> Box<dyn View> {
    let mut v = AgentPage { id: route.id.clone().unwrap_or_default(), agent: Err(String::new()), runs: Ok(Vec::new()), spent: None, team: None, columns: Vec::new(), clis: Vec::new(), rows: Rows::page() };
    v.load(ctx);
    Box::new(v)
}

pub struct AgentPage {
    id: String,
    agent: Result<Member, String>,
    runs: Result<Vec<Run>, String>,
    /// What its runs cost this month (None: couldn't say).
    spent: Option<i64>,
    /// Its team's name, and the columns it is on there.
    team: Option<String>,
    columns: Vec<String>,
    clis: Vec<Cli>,
    rows: Rows,
}

impl AgentPage {
    fn load(&mut self, ctx: &Ctx) {
        let s = ctx.source;
        self.agent = s.get_agent(&self.id).map_err(|e| e.0);
        self.runs = s.agent_runs(&self.id, RUNS).map_err(|e| e.0);
        self.spent = spend(ctx).ok().map(|m| m.get(&self.id).copied().unwrap_or(0));
        let on = all_agents(ctx).ok().and_then(|a| a.into_iter().find(|o| o.member.actor_id == self.id));
        self.team = on.as_ref().map(|o| o.team.clone());
        self.columns = on.map(|o| o.columns).unwrap_or_default();
        self.clis = s.list_clis().unwrap_or_default();
        if let Ok(runs) = &self.runs {
            self.rows.set_order(runs.iter().filter(|r| r.task_id.is_some()).map(|r| r.id.clone()).collect());
        }
    }

    fn open_run(&self, id: &str) -> Reply {
        let Some(run) = self.runs.as_ref().ok().and_then(|rs| rs.iter().find(|r| r.id == id)) else { return Reply::Done };
        match &run.task_id {
            Some(task) => Reply::Open(super::run::route(task, &run.id)),
            None => Reply::Say("This run is on no card: it has no log to open here.".into()),
        }
    }

    fn lines(&self, w: usize, ctx: &Ctx) -> Vec<Shown> {
        let t = ctx.theme;
        let mut lines: Vec<Shown> = Vec::new();
        let m = match &self.agent {
            Ok(m) => m,
            Err(e) => {
                lines.push((Line::from(Span::styled(format!(" Couldn't load the agent: {e}"), t.danger())), None));
                return lines;
            }
        };
        heading(&mut lines, "Settings", t);
        let cli = m.adapter.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| "claude_code".into());
        let cli_name = self.clis.iter().find(|c| c.id == cli).map(|c| c.name.clone()).unwrap_or_else(|| if cli == "claude_code" { "Claude Code".into() } else { cli.clone() });
        let kind = manage::kind_of(&cli, &self.clis);
        let mode = m.permission_mode.clone().unwrap_or_else(|| "acceptEdits".into());
        let spent = self.spent.map(text::cost);
        let budget = m.budget_usd_micros.map(|b| format!("${} a month", manage::dollars(Some(b))));
        lines.push((field("Runs on", Some(cli_name), w, t), None));
        lines.push((field("Model", Some(m.model.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| "Default".into())), w, t), None));
        lines.push((field("Effort", Some(m.effort.clone().filter(|s| !s.is_empty()).map(|e| if e == "xhigh" { "Extra high".into() } else { cap(&e) }).unwrap_or_else(|| "Default".into())), w, t), None));
        lines.push((field("Cards at once", Some(m.max_runs.to_string()), w, t), None));
        lines.push((field("Budget", budget.or_else(|| Some("No budget".into())), w, t), None));
        lines.push((field("This month", spent, w, t), None));
        let what = manage::mode_what(&kind, &mode).map(|x| format!(" · {x}")).unwrap_or_default();
        lines.push((cut_line(vec![Span::raw("   "), Span::styled(text::pad("Permission mode", 16), t.faint()), Span::styled(mode.clone(), t.text()), Span::styled(what, t.faint())], w), None));
        lines.push((field("Columns", Some(if self.columns.is_empty() { "None".into() } else { self.columns.join(", ") }), w, t), None));
        lines.push((field("Allowed", Some(match m.allowed_tools.len() { 0 => "No commands".to_string(), 1 => "1 command".into(), n => format!("{n} commands") }), w, t), None));
        for tool in &m.allowed_tools {
            lines.push((cut_line(vec![Span::raw(" ".repeat(19)), Span::styled(tool.clone(), t.dim())], w), None));
        }

        heading(&mut lines, "Instructions", t);
        match m.instructions_md.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(md) => lines.extend(crate::markdown::render(md, w.saturating_sub(4), 3, t).into_iter().map(|l| (l, None))),
            None => lines.push((Line::from(Span::styled("   No instructions: d writes them.", t.faint())), None)),
        }

        heading(&mut lines, "Recent runs", t);
        match &self.runs {
            Err(e) => lines.push((Line::from(Span::styled(format!("   Couldn't load its runs: {e}"), t.danger())), None)),
            Ok(runs) if runs.is_empty() => lines.push((Line::from(Span::styled("   No runs yet.", t.faint())), None)),
            Ok(runs) => {
                let ident = |r: &Run| match &r.task_id {
                    Some(id) => ctx.data.tasks.iter().find(|x| &x.id == id).map(|x| x.identifier.clone()).unwrap_or_else(|| "Card".into()),
                    None if r.trigger.contains("chat") => "Chat".into(),
                    None => "Board check".into(),
                };
                let id_w = runs.iter().map(|r| text::width(&ident(r))).max().unwrap_or(0);
                for r in runs {
                    let live = ctx.data.live.iter().any(|x| x.run_id == r.id);
                    let (state, style) = if live {
                        ("● at work".to_string(), t.live())
                    } else {
                        match (r.outcome.as_deref(), r.status.as_str()) {
                            (_, "failed") | (Some("failed"), _) => ("Failed".to_string(), t.danger()),
                            (Some(o), _) => (cap(&o.replace('_', " ")), t.dim()),
                            (None, s) => (cap(&s.replace('_', " ")), t.dim()),
                        }
                    };
                    let took = match (r.started_at, r.ended_at) {
                        (Some(a), Some(b)) => text::minutes(b - a),
                        (Some(a), None) if live => text::minutes(ctx.data.now - a),
                        _ => String::new(),
                    };
                    let title = r.task_id.as_ref().and_then(|id| ctx.data.tasks.iter().find(|x| &x.id == id)).map(|x| x.title.clone()).unwrap_or_default();
                    let figures = format!("{}  {}  {}", text::ago(r.created_at, ctx.data.now), took, text::cost(r.cost_usd_micros));
                    let mut spans = vec![Span::raw("   "), Span::styled(text::pad(&ident(r), id_w), t.dim()), Span::raw("  "), Span::styled(text::pad(&state, 11), style)];
                    let room = w.saturating_sub(3 + id_w + 2 + 11 + 2 + text::width(&figures) + 2);
                    spans.push(Span::raw("  "));
                    spans.push(Span::styled(text::pad(&text::cut(&title, room), room), t.text()));
                    spans.push(Span::raw("  "));
                    spans.push(Span::styled(figures, t.faint()));
                    lines.push((cut_line(spans, w), r.task_id.as_ref().map(|_| r.id.clone())));
                }
            }
        }
        lines
    }
}

impl View for AgentPage {
    fn info(&self) -> &'static ViewInfo {
        &INFO
    }

    fn changed(&mut self, changed: &Changed, ctx: &Ctx) {
        if changed.read("get_agent") || changed.read("agent_runs") || changed.read("get_team") {
            self.load(ctx);
        }
    }

    fn key(&mut self, k: KeyEvent, ctx: &Ctx) -> Reply {
        if k.code == KeyCode::Esc {
            return Reply::Back;
        }
        if is(&k, 'e') {
            return manage::agent_edit(&self.id, ctx);
        }
        if is(&k, 'd') {
            return manage::edit_instructions(&self.id, ctx);
        }
        if is(&k, 'p') {
            let paused = self.agent.as_ref().map(|m| m.status == "paused").unwrap_or(false);
            return manage::pause(&self.id, !paused, ctx);
        }
        match self.rows.key(&k) {
            Out::Open(id) => self.open_run(&id),
            Out::Moved => Reply::Done,
            Out::Ignored => Reply::Ignored,
        }
    }

    fn mouse(&mut self, m: MouseEvent, _ctx: &Ctx) -> Reply {
        match self.rows.mouse(&m) {
            Out::Open(id) => self.open_run(&id),
            Out::Moved => Reply::Done,
            Out::Ignored => Reply::Ignored,
        }
    }

    fn draw(&mut self, f: &mut Frame, area: Rect, ctx: &Ctx) {
        if area.width < 4 || area.height == 0 {
            return;
        }
        let t = ctx.theme;
        let w = area.width as usize;
        let head = match &self.agent {
            Ok(m) => {
                let mut after = vec![role_label(&m.role_key), cap(&m.status)];
                if ctx.data.teams.len() > 1
                    && let Some(team) = &self.team
                {
                    after.push(team.clone());
                }
                let mut spans = table::header(&m.name, &after.join(" · "), ctx.focused, t);
                let now = working(&self.id, ctx);
                if !now.is_empty() {
                    spans.push(Span::styled(format!("  ● at work on {}", now.join(", ")), t.live()));
                }
                spans
            }
            Err(_) => table::header("Agent", "", ctx.focused, t),
        };
        let body = Rect { y: area.y + 1, height: area.height.saturating_sub(1), ..area };
        let lines = self.lines(w, ctx);
        self.rows.draw(f, body, lines, ctx.focused, t);
        table::head_line(f, Rect { height: 1, ..area }, head, &self.rows.more(), t);
    }

    fn about(&self) -> About {
        let card = self.rows.selected.as_ref().and_then(|id| self.runs.as_ref().ok()?.iter().find(|r| &r.id == id)?.task_id.clone());
        About { agent: Some(self.id.clone()), card, ..About::default() }
    }
}
