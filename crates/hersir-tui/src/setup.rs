//! The first-time setup in the terminal (GA-444): the questions the window's onboarding asks, as one form ("Welcome to
//! Hersir"), while `onboarding_pending` says it waits. It opens over the board when hersir-tui starts (`offer`; never with
//! `--demo` or in `hersir chief`), and `>setup` opens it again; `>setup skip` leaves it for good.
//!
//! - **The questions:** your name (with what was found on this computer), your projects folder, the repositories in it,
//!   the team, what your agents may do, and the tools from Claude Code; then the answers with the first message to the
//!   Chief. Each starts with the window's default. The rules and the texts are the window's (`onboarding`).
//! - **Looking things up** takes a moment (the CLIs on your PATH, the folder's repositories), so it happens while the
//!   first question is asked, in jobs (`job`); Enter there waits for them.
//! - **Start** (`make`) does what the window's `finish` does, in its order (src/pages/OnboardingPage.tsx). What it made
//!   before it failed stays, and the next Start counts it in.
use crate::cmdline::Preview;
use crate::finder::Item;
use crate::form::{Answers, Ask, Enter, Form, Guide, Question, Summary};
use crate::job::{Caller, Job};
use crate::model::{McpCandidate, McpScan};
use crate::onboarding::{
    self as rules, Access, ChiefFolder, CliStatus, Existing, NewProject, RepoGroup, SEED_TEMPLATE, WELCOME,
};
use crate::source::{Answer, Commands, Source};
use crate::text;
use crate::views::{Ctx, Reply, Route};
use gizai_core::clis::Cli;
use gizai_core::folders::FolderCheck;
use gizai_core::model::Project;
use gizai_core::onboarding::OnboardingInput;
use gizai_core::project_scan::ProjectScan;
use gizai_core::templates::{Builtin, Plan};
use serde::Deserialize;
use serde_json::json;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// What it says when the setup no longer waits: it was finished or skipped, here or in the window.
pub const DONE_ALREADY: &str = "Hersir is set up already.";
/// What Esc says.
pub const CLOSED: &str = "Setup closed. >setup opens it again, >setup skip leaves it for good.";
/// What `>setup skip` says.
pub const SKIPPED: &str = "Setup skipped. Settings has everything it asks.";

/// How long Enter on the first question waits for your GitHub account alone: gh asks GitHub, which takes long without a
/// connection. Without it your own repositories are a client like any other, as in the window.
const ACCOUNT_WAIT: Duration = Duration::from_secs(4);

/// The setup's form when it waits, for the start of hersir-tui; None: it doesn't, or Hersir can't say.
pub fn offer(ctx: &Ctx) -> Option<Reply> {
    waits(ctx.source).unwrap_or(false).then(|| form(ctx))
}

/// `>setup`.
pub fn open(ctx: &Ctx) -> Reply {
    match waits(ctx.source) {
        Ok(true) => form(ctx),
        Ok(false) => Reply::Note(DONE_ALREADY.into()),
        Err(e) => Reply::Say(e.0),
    }
}

/// `>setup skip`.
pub fn skip(ctx: &Ctx) -> Reply {
    match waits(ctx.source) {
        Ok(true) => {}
        Ok(false) => return Reply::Note(DONE_ALREADY.into()),
        Err(e) => return Reply::Say(e.0),
    }
    match ctx.source.start("skip_onboarding", json!({})).wait() {
        Ok(_) => Reply::All(vec![Reply::Wrote(&["settings"]), Reply::Note(SKIPPED.into())]),
        Err(e) => Reply::Say(e.0),
    }
}

/// Whether the setup waits. What goes wrong is in the answer only, not in the status line.
fn waits(source: &dyn Source) -> Answer<bool> {
    crate::source::read("onboarding_pending", source.start("onboarding_pending", json!({})).wait()?)
}

/// The questions, with their lookups under way.
fn form(ctx: &Ctx) -> Reply {
    let state = Rc::new(RefCell::new(State::new(ctx)));
    let setup = Setup::new(state.clone());
    let s = |f: fn(&State, &Answers, i64) -> Ask| {
        let state = state.clone();
        move |a: &Answers, ctx: &Ctx| f(&state.borrow(), a, ctx.data.now)
    };
    let questions = vec![
        Question::new(NAME, "Your name", s(|s, _, _| Ask::Text { default: s.you.clone(), need: Some("Type your name to continue."), editor: false })),
        Question::new(FOLDER, "Projects folder", s(|s, _, _| Ask::Folder { default: s.guess.clone().unwrap_or_default() })).forgets(&[REPOS]),
        Question::new(REPOS, "Repositories", s(repositories)),
        Question::new(TEAM, "Team", s(teams)),
        Question::new(ACCESS, "What your agents may do", s(levels)),
        Question::new(TOOLS, "Tools from Claude Code", s(tools)),
    ];
    let keys = "Enter starts · Esc closes the setup · ↓ changes an answer";
    let never = Box::new(|_: &Answers, _: &Ctx| Ok(Reply::Done));
    Reply::Form(Box::new(Form::new("Welcome to Hersir", questions, "", keys, never).guided(setup)))
}

const NAME: &str = "name";
const FOLDER: &str = "folder";
const REPOS: &str = "repos";
const TEAM: &str = "team";
const ACCESS: &str = "access";
const TOOLS: &str = "tools";

// ---- what is known ----

/// What was looked up, and what a Start that failed halfway made.
#[derive(Default)]
struct State {
    /// Your name as Hersir has it.
    you: String,
    /// The first team's name: another template's team doesn't rename it.
    first_team: String,
    /// The projects there are.
    existing: Vec<Existing>,
    /// The CLIs listed and those found besides; None: not known (yet).
    clis: Option<(Vec<CliStatus>, Vec<Cli>)>,
    clis_problem: Option<String>,
    /// Your account on GitHub, when gh is logged in.
    account: Option<String>,
    /// The usual projects folder in your home folder that holds a repository.
    guess: Option<String>,
    /// The folders looked in, by their path as typed (`at`).
    scans: BTreeMap<String, Result<Scan, String>>,
    templates: Vec<Template>,
    mcp: Tools,
    /// The projects a Start that failed halfway made already: they aren't made twice, and the message still names them.
    added: Vec<NewProject>,
    /// The team it imported (its template and its id), so the next one doesn't import it again.
    team: Option<(String, String)>,
    /// What Start does now.
    doing: String,
}

/// A folder's repositories, and the folder as the Chief would get it (None without repositories).
struct Scan {
    found: ProjectScan,
    chief: Option<ChiefFolder>,
}

/// A team template, and what it brings (None: its preview was refused).
struct Template {
    key: String,
    name: String,
    plan: Option<Plan>,
}

/// The MCP servers found in this computer's Claude Codes that aren't in Hersir's list, the name each is imported under,
/// and the names in that list.
#[derive(Default)]
struct Tools {
    servers: Vec<McpCandidate>,
    names: BTreeMap<String, String>,
    existing: Vec<String>,
}

impl State {
    /// What Hersir answers at once: your name, the first team's and the projects. The rest is looked up (`Setup::new`).
    fn new(ctx: &Ctx) -> State {
        let you = ctx.source.you_id().and_then(|id| Ok(ctx.source.list_users()?.into_iter().find(|p| p.id == id).map(|p| p.name)));
        State {
            you: you.ok().flatten().unwrap_or_default(),
            first_team: ctx.source.get_team(None).map(|t| t.name).unwrap_or_default(),
            existing: ctx.source.list_projects().map(|list| existing(&list)).unwrap_or_default(),
            ..State::default()
        }
    }

    /// Whether Claude Code is installed (also while that isn't known, as the window).
    fn claude(&self) -> bool {
        self.clis.as_ref().is_none_or(|(listed, _)| rules::claude_code_found(listed))
    }

    /// The scan of the folder answered (before that, of the one the question starts with), when it has repositories.
    fn scan(&self, a: &Answers) -> Option<&Scan> {
        let folder = if a.has(FOLDER) { a.text(FOLDER) } else { self.guess.clone()? };
        self.scans.get(&at(&folder))?.as_ref().ok().filter(|s| !s.found.repos.is_empty())
    }

    fn groups(&self, a: &Answers) -> Vec<RepoGroup> {
        self.scan(a).map(|s| rules::group_repos(&s.found.repos, self.account.as_deref())).unwrap_or_default()
    }

    fn level(&self, a: &Answers) -> Access {
        rules::access_that_holds(Access::of(&a.one(ACCESS).unwrap_or_default()), self.claude(), self.scan(a).and_then(|s| s.chief.as_ref()))
    }

    fn template(&self, a: &Answers) -> (String, String) {
        let key = a.one(TEAM).unwrap_or_else(|| SEED_TEMPLATE.into());
        let name = self.templates.iter().find(|t| t.key == key).map(|t| t.plan.as_ref().map(|p| p.team_name.clone()).unwrap_or_else(|| t.name.clone()));
        (key, name.unwrap_or_else(|| "Software team".into()))
    }

    /// Everything Start needs from the answers: what the summary shows is what it makes.
    fn plan(&self, a: &Answers) -> ToMake {
        let scan = self.scan(a);
        let folder = scan.map(|s| s.found.folder.clone());
        let level = self.level(a);
        // the Chief may read the folder with every level above Careful
        let readable = level != Access::Careful && scan.and_then(|s| s.chief.as_ref()).is_some_and(|c| c.problem.is_none());
        let make = rules::projects_to_make(&self.groups(a), &a.many(REPOS), &BTreeMap::new(), &self.existing);
        let projects: Vec<NewProject> = self.added.iter().chain(make.iter().filter(|p| !self.added.iter().any(|x| x.repo_path == p.repo_path))).cloned().collect();
        let first_message = (!projects.is_empty()).then(|| rules::first_message(folder.as_deref(), &projects, readable));
        let (template, team_name) = self.template(a);
        let ticked = a.many(TOOLS);
        let servers = self.mcp.servers.iter().filter(|s| ticked.contains(&s.key)).filter_map(|s| Some((s.key.clone(), self.mcp.names.get(&s.key)?.clone()))).collect();
        ToMake {
            you: a.text(NAME),
            template,
            team_name,
            projects: make,
            servers,
            chief_folder: folder.filter(|_| readable),
            auto_mode: level == Access::Auto,
            first_message,
        }
    }
}

/// What Start makes, from the answers.
struct ToMake {
    you: String,
    template: String,
    team_name: String,
    projects: Vec<NewProject>,
    /// The servers to import: their key, and the name they get.
    servers: Vec<(String, String)>,
    chief_folder: Option<String>,
    auto_mode: bool,
    /// None: the welcome message (`WELCOME`).
    first_message: Option<String>,
}

fn existing(list: &[Project]) -> Vec<Existing> {
    list.iter().map(|p| Existing { key: p.key.clone(), repo_path: p.repo_path.clone() }).collect()
}

/// A folder as it is looked up: what is typed, with `~` as your home folder and without a slash at its end.
fn at(typed: &str) -> String {
    let path = crate::folder::expand(typed.trim());
    let short = path.trim_end_matches(std::path::is_separator);
    // "/" and "C:\" stay as they are
    if short.is_empty() || short.ends_with(':') { path } else { short.to_string() }
}

// ---- the questions ----

/// The repositories found, in the window's groups and order: each with its client and what it is. The active ones are
/// ticked, and one that is a project already can't be.
fn repositories(s: &State, a: &Answers, now: i64) -> Ask {
    let groups = s.groups(a);
    let widest = |names: &mut dyn Iterator<Item = usize>, most: usize| names.max().unwrap_or(0).min(most);
    let client = |g: &RepoGroup| g.client.clone().unwrap_or_else(|| "your own work".into());
    let name_w = widest(&mut groups.iter().flat_map(|g| g.repos.iter().map(|r| text::width(&rules::one_line(&r.name)))), 28);
    let client_w = widest(&mut groups.iter().map(|g| text::width(&client(g))), 20);
    let items = groups.iter().flat_map(|g| g.repos.iter().map(move |r| (g, r))).map(|(g, r)| {
        let extra = format!("  {}  {}", text::pad(&client(g), client_w), rules::repo_line(r, now));
        let item = Item::new(r.path.clone(), r.name.clone(), text::pad(&rules::one_line(&r.name), name_w), extra);
        if r.project.is_some() { item.fixed() } else { item }
    }).collect();
    let default = s.scan(a).map(|s| rules::default_picks(&s.found.repos, now)).unwrap_or_default();
    Ask::Many { items, default }
}

/// The team templates with the agents each brings, the Software team first and chosen.
fn teams(s: &State, _: &Answers, _: i64) -> Ask {
    let mut items: Vec<Item> = s.templates.iter().map(|t| {
        let agents: Vec<&str> = t.plan.iter().flat_map(|p| &p.agents).map(|a| a.name.strip_suffix(" Agent").unwrap_or(&a.name)).collect();
        let extra = if agents.is_empty() { String::new() } else { format!("  {}", agents.join(", ")) };
        Item::new(t.key.clone(), t.name.clone(), t.name.clone(), extra)
    }).collect();
    // the first team is made from it already, also when the templates can't be read
    match items.iter().position(|it| it.id == SEED_TEMPLATE) {
        Some(i) => items[..=i].rotate_right(1),
        None => items.insert(0, Item::new(SEED_TEMPLATE, "Software team", "Software team", "")),
    }
    Ask::One { items, default: Some(SEED_TEMPLATE.into()), preview: Preview::None }
}

/// The levels that can be picked now, with what each allows; Careful first.
fn levels(s: &State, a: &Answers, _: i64) -> Ask {
    let folder = s.scan(a).and_then(|s| s.chief.as_ref());
    let items = rules::ACCESS.iter().filter_map(|(level, title, _)| {
        let l = rules::access_line(*level, s.claude(), folder);
        let gap = " ".repeat("Full speed".len() + 2 - title.len());
        (!l.off).then(|| Item::new(level.key(), *title, *title, format!("{gap}{}", l.line)))
    }).collect();
    Ask::One { items, default: Some(s.level(a).key().into()), preview: Preview::None }
}

/// The servers found in Claude Code, none ticked: the name each gets here, the Claude Code it is in, and its command or
/// address.
fn tools(s: &State, _: &Answers, _: i64) -> Ask {
    let name_of = |c: &McpCandidate| s.mcp.names.get(&c.key).cloned().unwrap_or_else(|| c.name.clone());
    let name_w = s.mcp.servers.iter().map(|c| text::width(&name_of(c))).max().unwrap_or(0).min(24);
    let items = s.mcp.servers.iter().map(|c| {
        let name = name_of(c);
        let from = if name == c.name { c.account.clone() } else { format!("{} in {}", rules::one_line(&c.name), c.account) };
        let gap = " ".repeat(name_w.saturating_sub(text::width(&name)) + 2);
        Item::new(c.key.clone(), name.clone(), name, format!("{gap}{from} · {}", rules::one_line(&rules::server_where(c))))
    }).collect();
    Ask::Many { items, default: Vec::new() }
}

// ---- looking things up ----

/// What a lookup found.
enum Found {
    Clis(Answer<(Vec<CliStatus>, Vec<Cli>)>),
    Account(Option<String>),
    Guess(Option<(String, Result<Scan, String>)>),
    Folder(String, Result<Scan, String>),
    Templates(Vec<Template>),
    Tools(Option<Tools>),
}

/// What a lookup is for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum About {
    /// The questions: the first one waits for it.
    Questions,
    /// Your GitHub account: the first question waits for it, but not long.
    Account,
    /// The folder typed.
    Folder,
}

struct Setup {
    state: Rc<RefCell<State>>,
    lookups: Vec<(About, Job<Found>)>,
    /// Start, under way: what happens next, or why it couldn't.
    making: Option<Job<Result<Reply, String>>>,
    /// The folder the lookup `About::Folder` looks in.
    looks_in: String,
    /// Since when Enter on the first question waits for your GitHub account alone.
    waits_for_account: Option<Instant>,
}

impl Setup {
    /// Starts every lookup the window's onboarding does when it opens.
    fn new(state: Rc<RefCell<State>>) -> Setup {
        let lookups = vec![
            (About::Questions, Job::new(|h| async move { Found::Clis(find_clis(h).await) })),
            (About::Account, Job::new(|h| async move { Found::Account(account(h).await) })),
            (About::Questions, Job::new(|h| async move {
                let guess = h.ask::<Option<String>>("projects_folder_guess", json!({})).await.ok().flatten().filter(|g| !g.trim().is_empty());
                match guess {
                    Some(folder) => Found::Guess(Some((folder.clone(), look_in(h, at(&folder)).await))),
                    None => Found::Guess(None),
                }
            })),
            (About::Questions, Job::new(|h| async move { Found::Templates(find_templates(h).await) })),
            (About::Questions, Job::new(|h| async move { Found::Tools(find_tools(h).await.ok()) })),
        ];
        Setup { state, lookups, making: None, looks_in: String::new(), waits_for_account: None }
    }

    fn looks_up(&self, what: About) -> bool {
        self.lookups.iter().any(|(about, _)| *about == what)
    }

    /// Looks in a folder; an earlier one typed is no longer waited for.
    fn look(&mut self, folder: String) {
        self.lookups.retain(|(about, _)| *about != About::Folder);
        self.state.borrow_mut().scans.remove(&folder);
        self.looks_in = folder.clone();
        self.lookups.push((About::Folder, Job::new(|h| async move {
            let found = look_in(h, folder.clone()).await;
            Found::Folder(folder, found)
        })));
    }

    fn found(&self, found: Found) {
        let mut s = self.state.borrow_mut();
        match found {
            Found::Clis(Ok(clis)) => s.clis = Some(clis),
            Found::Clis(Err(e)) => s.clis_problem = Some(e.0),
            Found::Account(account) => s.account = account,
            Found::Guess(None) => {}
            Found::Guess(Some((folder, scan))) => {
                s.scans.insert(at(&folder), scan);
                s.guess = Some(folder);
            }
            Found::Folder(folder, scan) => {
                s.scans.insert(folder, scan);
            }
            Found::Templates(list) => s.templates = list,
            Found::Tools(tools) => s.mcp = tools.unwrap_or_default(),
        }
    }
}

/// find_clis reads your login shell's PATH again, so a CLI installed a moment ago is found.
async fn find_clis(h: Caller) -> Answer<(Vec<CliStatus>, Vec<Cli>)> {
    let found = h.ask("find_clis", json!({})).await?;
    Ok((h.ask("list_clis", json!({})).await?, found))
}

async fn account(h: Caller) -> Option<String> {
    #[derive(Deserialize)]
    struct Github {
        account: Option<String>,
    }
    h.ask::<Github>("github_status", json!({})).await.ok()?.account.filter(|a| !a.is_empty())
}

/// The repositories in a folder, and whether the Chief may have it, by the agent form's rules.
async fn look_in(h: Caller, folder: String) -> Result<Scan, String> {
    let found: ProjectScan = h.ask("scan_projects_folder", json!({ "folder": folder })).await.map_err(|e| e.0)?;
    if found.repos.is_empty() {
        return Ok(Scan { found, chief: None });
    }
    let path = found.folder.clone();
    let checked: Answer<Vec<FolderCheck>> = h.ask("check_agent_folders", json!({ "folders": [{ "path": path, "access": "read" }] })).await;
    let problem = match checked {
        Ok(list) => list.into_iter().next().and_then(|c| c.error),
        Err(e) => Some(e.0),
    };
    Ok(Scan { found, chief: Some(ChiefFolder { path, problem }) })
}

async fn find_templates(h: Caller) -> Vec<Template> {
    let list: Vec<Builtin> = h.ask("team_templates", json!({})).await.unwrap_or_default();
    let mut out = Vec::new();
    for Builtin { key, name, .. } in list {
        let plan = h.ask("preview_team_template", json!({ "source": { "builtin": key } })).await.ok();
        out.push(Template { key, name, plan });
    }
    out
}

/// An MCP server in Hersir's list: its name is all the setup needs.
#[derive(Deserialize)]
struct Server {
    name: String,
}

async fn find_tools(h: Caller) -> Answer<Tools> {
    let scan: McpScan = h.ask("scan_claude_code_mcp", json!({})).await?;
    let list: Vec<Server> = h.ask("list_mcp_servers", json!({})).await?;
    let existing: Vec<String> = list.into_iter().map(|s| s.name).collect();
    let servers: Vec<McpCandidate> = scan.servers.into_iter().filter(|s| !s.already).collect();
    Ok(Tools { names: rules::import_names(&servers, &existing), servers, existing })
}

// ---- Start ----

/// Makes what the summary says, as the window's `finish`: each part looks at what is there by now, so a Start after one
/// that failed halfway makes nothing twice.
async fn make(h: Caller, state: Rc<RefCell<State>>, plan: ToMake) -> Result<Reply, String> {
    let mut now: Vec<NewProject> = Vec::new();
    let made = make_all(&h, &state, &plan, &mut now).await;
    if made.is_err() {
        // what was made stays: the next Start, its keys and the message count it in
        let list = h.ask::<Vec<Project>>("list_projects", json!({})).await;
        let mut s = state.borrow_mut();
        s.added.extend(now);
        if let Ok(list) = list {
            s.existing = existing(&list);
        }
    }
    made
}

async fn make_all(h: &Caller, state: &Rc<RefCell<State>>, plan: &ToMake, now: &mut Vec<NewProject>) -> Result<Reply, String> {
    let say = |doing: String| state.borrow_mut().doing = doing;
    let why = |e: crate::source::SourceError| e.0;

    // the window, or another hersir-tui, may have set Hersir up meanwhile
    say("Starting…".into());
    if !h.ask::<bool>("onboarding_pending", json!({})).await.map_err(why)? {
        return Ok(Reply::Note(DONE_ALREADY.into()));
    }

    // the coding CLIs found are added without asking; saving gives each the id `agents_cli` needs
    let to_save = state.borrow().clis.as_ref().and_then(|(listed, found)| rules::clis_to_save(listed, found));
    if let Some(clis) = to_save {
        say("Adding the coding CLIs".into());
        let listed: Vec<CliStatus> = h.ask("save_clis", json!({ "clis": clis })).await.map_err(why)?;
        state.borrow_mut().clis = Some((listed, Vec::new()));
    }

    // the Software team is the first team already; another template becomes a team of its own, which gets the projects
    let seed = plan.template == SEED_TEMPLATE;
    let mut team_id = None;
    if !seed {
        let had = state.borrow().team.clone().filter(|(template, _)| *template == plan.template).map(|(_, id)| id);
        team_id = Some(match had {
            Some(id) => id,
            None => {
                say(format!("Adding the {}", plan.team_name));
                let id: String = h.ask("import_team_template", json!({ "source": { "builtin": plan.template }, "name": plan.team_name })).await.map_err(why)?;
                state.borrow_mut().team = Some((plan.template.clone(), id.clone()));
                id
            }
        });
    }

    #[derive(Deserialize)]
    struct Named {
        id: String,
        name: String,
    }
    let clients: Vec<Named> = h.ask("list_clients", json!({})).await.map_err(why)?;
    let mut clients: BTreeMap<String, String> = clients.into_iter().map(|c| (c.name.to_lowercase(), c.id)).collect();
    let have: Vec<Project> = h.ask("list_projects", json!({})).await.map_err(why)?;
    let make: Vec<&NewProject> = plan.projects.iter().filter(|p| !have.iter().any(|x| x.repo_path.as_deref() == Some(&p.repo_path))).collect();
    for (i, p) in make.iter().enumerate() {
        say(format!("Adding {}, {} of {}", p.name, i + 1, make.len()));
        add(h, p, &mut clients, team_id.as_deref()).await.map_err(|e| format!("{} couldn't be added: {e}", p.name))?;
        now.push((*p).clone());
    }

    // a server an earlier Start imported is in the list by now, under the name it was given
    if !plan.servers.is_empty() {
        let before = state.borrow().mcp.existing.clone();
        let list: Vec<Server> = h.ask("list_mcp_servers", json!({})).await.map_err(why)?;
        let imported: Vec<String> = list.into_iter().map(|s| s.name).filter(|n| !before.contains(n)).collect();
        let picks: Vec<_> = plan.servers.iter().filter(|(_, name)| !imported.contains(name)).map(|(key, name)| json!({ "key": key, "name": name })).collect();
        if !picks.is_empty() {
            say(if picks.len() == 1 { "Adding 1 MCP server".into() } else { format!("Adding {} MCP servers", picks.len()) });
            h.call("import_mcp_servers", json!({ "picks": picks })).await.map_err(why)?;
        }
    }

    let (input, claude) = {
        let s = state.borrow();
        let agents_cli = s.clis.as_ref().and_then(|(listed, found)| rules::agents_cli(&rules::cli_rows(listed, found)));
        let team_name = if seed || s.first_team.is_empty() { plan.team_name.clone() } else { s.first_team.clone() };
        let input = OnboardingInput {
            you_name: plan.you.clone(),
            team_name,
            agents_cli,
            chief_folder: plan.chief_folder.clone(),
            auto_mode: plan.auto_mode,
            first_message: plan.first_message.clone(),
        };
        (input, s.claude())
    };
    say(if claude { "Starting the Chief's chat".into() } else { "Saving your answers".into() });
    let chat: Option<String> = h.ask("finish_onboarding", json!({ "input": input })).await.map_err(why)?;
    let wrote = Reply::Wrote(&["actors", "chat_messages", "chat_threads", "clients", "projects", "settings", "team", "teams", "workflow_states"]);
    Ok(Reply::All(match chat {
        Some(id) => vec![wrote, Reply::Open(Route::item("chat", &id))],
        None => vec![wrote, Reply::Go("board"), Reply::Note(rules::no_chat_note(claude).into())],
    }))
}

/// Adds a project, its client first when there is none by that name.
async fn add(h: &Caller, p: &NewProject, clients: &mut BTreeMap<String, String>, team_id: Option<&str>) -> Answer<()> {
    let client_id = match &p.client {
        None => None,
        Some(name) => Some(match clients.get(&name.to_lowercase()) {
            Some(id) => id.clone(),
            None => {
                let id: String = h.ask("save_client", json!({ "id": null, "input": { "name": name } })).await?;
                clients.insert(name.to_lowercase(), id.clone());
                id
            }
        }),
    };
    let input = json!({
        "clientId": client_id, "name": p.name, "key": p.key, "repoPath": p.repo_path, "repoUrl": p.repo_url,
        "defaultBranch": p.default_branch, "teamId": team_id,
    });
    h.call("save_project", json!({ "id": null, "input": input })).await.map(drop)
}

// ---- the form's guide ----

impl Guide for Setup {
    fn go_on(&mut self, ctx: &Ctx) -> Option<Result<Reply, String>> {
        if let Some(job) = &mut self.making {
            let done = job.go_on(ctx.source)?;
            self.making = None;
            return Some(done);
        }
        let mut found = Vec::new();
        self.lookups.retain_mut(|(_, job)| match job.go_on(ctx.source) {
            Some(f) => {
                found.push(f);
                false
            }
            None => true,
        });
        for f in found {
            self.found(f);
        }
        None
    }

    fn busy(&self) -> bool {
        self.making.is_some() || !self.lookups.is_empty()
    }

    fn knows(&self) -> bool {
        !self.looks_up(About::Questions)
    }

    fn asks(&self, key: &str, answers: &Answers) -> bool {
        let s = self.state.borrow();
        match key {
            REPOS => s.scan(answers).is_some(),
            TOOLS => !s.mcp.servers.is_empty(),
            _ => true,
        }
    }

    fn notes(&self, key: &str, typed: &str) -> Vec<String> {
        let s = self.state.borrow();
        if key == NAME { self.found_here(&s) } else { self.in_folder(&s, typed) }
    }

    fn completed(&mut self, _key: &str, typed: &str) {
        let folder = at(typed);
        if !folder.is_empty() && std::path::Path::new(&folder).is_dir() && !matches!(self.state.borrow().scans.get(&folder), Some(Ok(_))) {
            self.look(folder);
        }
    }

    fn enter(&mut self, key: &str, typed: &str, waited: bool) -> Enter {
        if key == NAME {
            if self.looks_up(About::Questions) {
                return Enter::Wait;
            }
            if self.looks_up(About::Account) {
                if self.waits_for_account.get_or_insert_with(Instant::now).elapsed() < ACCOUNT_WAIT {
                    return Enter::Wait;
                }
                // not waited for any longer, also later: the groups stay as the questions show them
                self.lookups.retain(|(about, _)| *about != About::Account);
            }
            return Enter::Go;
        }
        let folder = at(typed);
        if folder.is_empty() {
            return Enter::Go;
        }
        let looked = self.state.borrow().scans.get(&folder).map(|s| s.as_ref().is_ok_and(|s| !s.found.repos.is_empty()));
        match looked {
            Some(true) => Enter::Go,
            // nothing there: it says so first, and the next Enter goes on without projects
            Some(false) if waited => Enter::Stay,
            Some(false) => Enter::Go,
            None => {
                if !self.looks_up(About::Folder) || self.looks_in != folder {
                    self.look(folder);
                }
                Enter::Wait
            }
        }
    }

    fn taken(&self, key: &str, ids: &[String], answers: &Answers) -> Option<String> {
        (key == REPOS).then(|| rules::picks_line(&self.state.borrow().groups(answers), ids))
    }

    fn summary(&self, answers: &Answers) -> Summary {
        let s = self.state.borrow();
        if !s.claude() {
            return Summary { done: "Add my projects".into(), text: None };
        }
        let message = s.plan(answers).first_message.unwrap_or_else(|| WELCOME.into());
        Summary { done: "Start with the Chief".into(), text: Some(("Your first message to the Chief:".into(), message)) }
    }

    fn make(&mut self, answers: &Answers) {
        let plan = self.state.borrow().plan(answers);
        let state = self.state.clone();
        self.state.borrow_mut().doing = "Starting…".into();
        self.making = Some(Job::new(|h| make(h, state, plan)));
    }

    fn making(&self) -> Option<String> {
        self.making.as_ref().map(|_| self.state.borrow().doing.clone())
    }

    fn closed(&self) -> Reply {
        Reply::Note(CLOSED.into())
    }
}

impl Setup {
    /// Under your name: what was found on this computer, and where a backup is restored.
    fn found_here(&self, s: &State) -> Vec<String> {
        let mut says = Vec::new();
        if let Some((listed, found)) = &s.clis {
            let rows = rules::cli_rows(listed, found);
            let works: Vec<&str> = rows.iter().filter(|r| r.problem.is_none()).map(|r| r.cli.name.as_str()).collect();
            if !works.is_empty() {
                says.push(format!("Found on this computer: {}", works.join(" · ")));
            }
            says.extend(rows.iter().filter_map(|r| Some(format!("{}: {}", r.cli.name, r.problem.as_ref()?))));
        }
        says.extend(s.clis_problem.clone());
        says.extend(s.account.as_ref().map(|a| format!("GitHub: {a}")));
        if self.looks_up(About::Questions) {
            says.push("Looking for coding CLIs and projects on this computer…".into());
        } else if self.looks_up(About::Account) && self.waits_for_account.is_some() {
            says.push("Asking gh for your GitHub account…".into());
        }
        if !s.claude() {
            says.push(format!("Claude Code isn't installed, and the Chief needs it: {}", rules::CLAUDE_CODE_DOCS));
        }
        says.push("Have a backup in Hersir Cloud? Restore it in the window: hersir --window.".into());
        says
    }

    /// Under the projects folder: how many repositories it holds, or what is wrong with it.
    fn in_folder(&self, s: &State, typed: &str) -> Vec<String> {
        const ON: &str = "Enter goes on without projects.";
        let folder = at(typed);
        if folder.is_empty() {
            return vec![format!("No folder. {ON} You can add them later with >project add.")];
        }
        match s.scans.get(&folder) {
            None if self.looks_up(About::Folder) && self.looks_in == folder => vec!["Looking for repositories…".into()],
            None => vec!["Enter looks for the git repositories in it.".into()],
            Some(Err(why)) => vec![why.clone(), ON.into()],
            Some(Ok(scan)) => {
                let mut says = match (scan.found.repos.len(), scan.found.problems.is_empty()) {
                    (0, true) => vec![format!("There are no git repositories in {folder}.")],
                    (0, false) => vec![],
                    (1, _) => vec!["1 repository".into()],
                    (n, _) => vec![format!("{n} repositories")],
                };
                says.extend(scan.found.problems.iter().cloned());
                if scan.found.repos.is_empty() {
                    says.push(ON.into());
                }
                says
            }
        }
    }
}
