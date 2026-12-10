//! The rules of the first-time setup (GA-444; `setup` asks and draws it): the coding CLIs found on this computer, the
//! repositories a scan found as groups to tick, the projects Start makes from them, what the agents may do, and the
//! chat's first message. It draws nothing and asks Hersir nothing.
//!
//! **The same rules as the window's, in src/lib/onboarding.ts, word for word: a change to one is a change to both.**
//! Only `no_chat_note` has words of its own, as the Chief is in a pane here, and `import_names` is the terminal's alone
//! (the window asks for another name).
use crate::model::McpCandidate;
use crate::text;
use gizai_core::clis::{CLAUDE_CODE, Cli};
use gizai_core::mcp_servers::{McpServer, name_problem};
use gizai_core::project_scan::FoundRepo;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::BTreeMap;

/// The chat's first message when Start made no projects, yours, word for word: finishing sends it, and the summary
/// shows it first, so nothing is sent in your name unseen.
pub use gizai_core::onboarding::WELCOME;

/// Where to read how to install Claude Code (the page docs/install.md links).
pub const CLAUDE_CODE_DOCS: &str = "https://docs.claude.com/en/docs/claude-code";

/// The coding CLIs Hersir knows how to find besides the built-in Claude Code: `KNOWN` in src-tauri/src/clis.rs.
pub const KNOWN_CLIS: &[&str] = &["Codex", "Gemini", "OpenCode", "Cursor Agent", "Crush"];

/// The built-in template a new install's first team is made from already (`templates::SOFTWARE`).
pub const SEED_TEMPLATE: &str = "software";

// ---- the coding CLIs ----

/// `list_clis`' answer: a CLI and the program that would run (none: not found, with the reason).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CliStatus {
    #[serde(flatten)]
    pub cli: Cli,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub problem: Option<String>,
}

/// A CLI's key: its name in lower case (Settings → Coding CLIs gives each its own name).
fn cli_key(c: &Cli) -> String {
    trim(&c.name).to_lowercase()
}

/// A CLI found on this computer.
#[derive(Debug, Clone, PartialEq)]
pub struct CliRow {
    pub key: String,
    pub cli: Cli,
    /// Claude Code: always in Settings → Coding CLIs.
    pub built_in: bool,
    /// Why it can't run although it is found (on Windows, Claude Code without Git Bash).
    pub problem: Option<String>,
}

/// The CLIs in Settings → Coding CLIs whose program is found (`listed`: list_clis) and the ones found but not listed yet
/// (`found`: find_clis). Claude Code first, then the others in `KNOWN_CLIS`' order.
pub fn cli_rows(listed: &[CliStatus], found: &[Cli]) -> Vec<CliRow> {
    let mut rows: Vec<CliRow> = listed.iter().filter(|c| has_path(c))
        .map(|c| CliRow { key: cli_key(&c.cli), cli: c.cli.clone(), built_in: c.cli.id == CLAUDE_CODE, problem: c.problem.clone() }).collect();
    for c in found {
        if !rows.iter().any(|r| r.key == cli_key(c)) {
            rows.push(CliRow { key: cli_key(c), cli: c.clone(), built_in: false, problem: None });
        }
    }
    let order = |r: &CliRow| if r.built_in { 0 } else { 1 + KNOWN_CLIS.iter().position(|n| n.to_lowercase() == r.key).unwrap_or(KNOWN_CLIS.len()) };
    rows.sort_by_key(order);
    rows
}

fn has_path(c: &CliStatus) -> bool {
    c.path.as_deref().is_some_and(|p| !p.is_empty())
}

/// Whether Claude Code is installed: list_clis found its program.
pub fn claude_code_found(listed: &[CliStatus]) -> bool {
    listed.iter().find(|c| c.cli.id == CLAUDE_CODE).is_some_and(has_path)
}

/// What the setup saves in Settings → Coding CLIs (save_clis takes the whole list, without the built-in Claude Code):
/// what is listed, plus the ones found. None when none is new.
pub fn clis_to_save(listed: &[CliStatus], found: &[Cli]) -> Option<Vec<Cli>> {
    let mut now: Vec<Cli> = listed.iter().filter(|c| c.cli.id != CLAUDE_CODE).map(|c| c.cli.clone()).collect();
    let add: Vec<Cli> = found.iter().filter(|c| !now.iter().any(|l| cli_key(l) == cli_key(c))).cloned().collect();
    if add.is_empty() {
        return None;
    }
    now.extend(add);
    Some(now)
}

/// The CLI the agents that build get: Claude Code when it is found, else the first one found. None before it is saved.
pub fn agents_cli(rows: &[CliRow]) -> Option<String> {
    rows.iter().find(|r| r.built_in).or(rows.first()).map(|r| r.cli.id.clone()).filter(|id| !id.is_empty())
}

/// Why there is no chat with the Chief after finishing (finish_onboarding gave none), shown on the board. The window's
/// points at its Chat page; here the Chief has a pane.
pub fn no_chat_note(claude_code: bool) -> &'static str {
    if claude_code {
        "The Chief's chat couldn't start. Ask in the Chief's pane instead."
    } else {
        "There's no chat with the Chief yet: it needs Claude Code, which isn't installed. Once it is, the Chief's pane starts it."
    }
}

// ---- the repositories a scan found ----

/// A repository whose HEAD moved in the last 90 days is ticked to start with.
pub const ACTIVE_DAYS: i64 = 90;
const DAY: i64 = 86_400_000;

/// A space as JavaScript's `\s` and `trim` count them: Unicode's, with the byte order mark and without NEL.
fn space(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}'
}

fn trim(s: &str) -> &str {
    s.trim_matches(space)
}

/// The owner in a repository's link: "https://github.com/yotech-ai/hersir" and "git@gitlab.com:yotech-ai/hersir.git" →
/// "yotech-ai". None for a path on this computer, or a link whose path starts in a home folder.
pub fn owner_of(url: Option<&str>) -> Option<String> {
    let link = trim(url.unwrap_or(""));
    let path = web_path(link).or_else(|| scp_path(link)).filter(|p| !p.contains(['\n', '\r', '\u{2028}', '\u{2029}']))?;
    let mut parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    // Azure DevOps over SSH: ssh.dev.azure.com:v3/<organisation>/<project>/<repository>
    if parts.first() == Some(&"v3") && link.contains("ssh.dev.azure.com") {
        parts.remove(0);
    }
    (parts.len() >= 2 && !parts[0].starts_with(['~', '.'])).then(|| parts[0].to_string())
}

/// The path of `scheme://[user@]host[:port]/path`.
fn web_path(link: &str) -> Option<&str> {
    let (scheme, rest) = link.split_once("://")?;
    let (host, path) = rest.split_once('/')?;
    (["http", "https", "ssh", "git"].contains(&scheme) && !host.is_empty() && !path.is_empty()).then_some(path)
}

/// The path of git's own `user@host:path`.
fn scp_path(link: &str) -> Option<&str> {
    let (host, path) = link.split_once(':')?;
    (!host.is_empty() && !host.contains('/') && !path.is_empty() && !path.starts_with('/')).then_some(path)
}

/// A name read from disk, on one line: it becomes a project's name and a line of the chat's first message.
pub fn one_line(s: &str) -> String {
    s.split(space).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

const ACRONYMS: &[&str] = &["ai", "io", "ui", "ux", "it", "hq", "bv", "nv"];

/// A client's name from an owner: "groene-fiets" → "Groene Fiets", "yotech-ai" → "Yotech AI". A word that has a capital
/// keeps its own ("ErwinWijnveld").
pub fn client_name(owner: &str) -> String {
    let words: Vec<String> = owner.split(|c: char| matches!(c, '-' | '_' | '.') || space(c)).filter(|w| !w.is_empty())
        .map(|w| {
            if w.contains(|c: char| c.is_ascii_uppercase()) {
                return w.to_string();
            }
            if ACRONYMS.contains(&w) {
                return w.to_uppercase();
            }
            let mut cs = w.chars();
            cs.next().map(|c| c.to_uppercase().chain(cs).collect()).unwrap_or_default()
        })
        .collect();
    if words.is_empty() { owner.to_string() } else { words.join(" ") }
}

/// The repositories of one client, or your own work (`client` None): no link, or one under your own account.
#[derive(Debug, Clone, PartialEq)]
pub struct RepoGroup {
    pub key: String,
    pub client: Option<String>,
    pub repos: Vec<FoundRepo>,
}

/// One group per owner, the biggest first, then your own work. `you` is your account on the git host. Within a group the
/// newest first, and the ones that are a project already last.
pub fn group_repos(repos: &[FoundRepo], you: Option<&str>) -> Vec<RepoGroup> {
    let you = you.map(str::to_lowercase);
    let mut groups: Vec<RepoGroup> = vec![];
    let mut own: Vec<FoundRepo> = vec![];
    for r in repos {
        let Some(owner) = owner_of(r.remote_url.as_deref()).filter(|o| Some(o.to_lowercase()) != you) else {
            own.push(r.clone());
            continue;
        };
        let key = owner.to_lowercase();
        match groups.iter_mut().find(|g| g.key == key) {
            Some(g) => g.repos.push(r.clone()),
            None => groups.push(RepoGroup { key, client: Some(client_name(&owner)), repos: vec![r.clone()] }),
        }
    }
    let newest = |a: &FoundRepo, b: &FoundRepo| {
        is_project(a).cmp(&is_project(b)).then_with(|| b.last_activity_at.unwrap_or(0).cmp(&a.last_activity_at.unwrap_or(0)))
    };
    for g in &mut groups {
        g.repos.sort_by(newest);
    }
    groups.sort_by(|a, b| b.repos.len().cmp(&a.repos.len()).then_with(|| by_name(a.client.as_deref().unwrap_or(""), b.client.as_deref().unwrap_or(""))));
    if !own.is_empty() {
        own.sort_by(newest);
        groups.push(RepoGroup { key: String::new(), client: None, repos: own });
    }
    groups
}

fn is_project(r: &FoundRepo) -> bool {
    r.project.as_deref().is_some_and(|p| !p.is_empty())
}

/// Two names as the window's `localeCompare` puts them: by their letters without accents or capitals, then the accents,
/// then a small letter before its capital.
fn by_name(a: &str, b: &str) -> Ordering {
    let plain = |s: &str| crate::manage::bare(s).to_lowercase();
    plain(a).cmp(&plain(b)).then_with(|| a.to_lowercase().cmp(&b.to_lowercase())).then_with(|| b.cmp(a))
}

pub fn is_active(r: &FoundRepo, now: i64) -> bool {
    r.last_activity_at.is_some_and(|at| now - at <= ACTIVE_DAYS * DAY)
}

/// The repositories ticked to start with, by their folder: the active ones that aren't a project yet.
pub fn default_picks(repos: &[FoundRepo], now: i64) -> Vec<String> {
    repos.iter().filter(|r| is_active(r, now) && !is_project(r)).map(|r| r.path.clone()).collect()
}

/// A row's right side: "Laravel · 3d ago", or that it is a project already.
pub fn repo_line(r: &FoundRepo, now: i64) -> String {
    if let Some(name) = r.project.as_deref().filter(|p| !p.is_empty()) {
        return format!("Already a project: {name}");
    }
    let when = match r.last_activity_at {
        Some(at) if at != 0 => text::ago(at, now),
        _ => "no commits".to_string(),
    };
    r.stack.iter().cloned().chain([when]).collect::<Vec<_>>().join(" · ")
}

/// "1 project, your own work", "7 projects for 3 clients".
pub fn picks_line(groups: &[RepoGroup], picked: &[String]) -> String {
    let chosen: Vec<(&RepoGroup, usize)> = groups.iter().map(|g| (g, g.repos.iter().filter(|r| picked.contains(&r.path)).count())).filter(|(_, n)| *n > 0).collect();
    let n: usize = chosen.iter().map(|(_, n)| n).sum();
    if n == 0 {
        return "No projects ticked".into();
    }
    let clients = chosen.iter().filter(|(g, _)| g.client.is_some()).count();
    let projects = if n == 1 { "1 project".to_string() } else { format!("{n} projects") };
    match clients {
        0 => format!("{projects}, your own work"),
        1 => format!("{projects} for 1 client"),
        c => format!("{projects} for {c} clients"),
    }
}

// ---- what finishing makes ----

/// A project Start makes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewProject {
    pub client: Option<String>,
    pub name: String,
    pub key: String,
    pub repo_path: String,
    pub repo_url: Option<String>,
    pub default_branch: Option<String>,
}

/// A project there is: its task key and its folder, all `projects_to_make` needs of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Existing {
    pub key: String,
    pub repo_path: Option<String>,
}

/// The project Start makes for each ticked repository, under its group's client (`names`: the ones renamed, by group
/// key; only the window renames). A repository that `existing` has as a project already is left out, and no key of
/// theirs is used again.
pub fn projects_to_make(groups: &[RepoGroup], picked: &[String], names: &BTreeMap<String, String>, existing: &[Existing]) -> Vec<NewProject> {
    let mut keys: Vec<String> = existing.iter().map(|p| p.key.clone()).collect();
    let mut out = vec![];
    for g in groups {
        for r in &g.repos {
            if !picked.contains(&r.path) || is_project(r) || existing.iter().any(|p| p.repo_path.as_deref() == Some(&r.path)) {
                continue;
            }
            let key = free_key(&r.name, &keys);
            keys.push(key.clone());
            let client = g.client.as_ref().map(|own| names.get(&g.key).map(|n| one_line(n)).filter(|n| !n.is_empty()).unwrap_or_else(|| own.clone()));
            let name = Some(one_line(&r.name)).filter(|n| !n.is_empty()).unwrap_or_else(|| key.clone());
            out.push(NewProject { client, name, key, repo_path: r.path.clone(), repo_url: r.remote_url.clone(), default_branch: r.branch.clone() });
        }
    }
    out
}

/// A key none of `taken` is, 2 to 6 characters: gizai-core's, on the name without its accents, as the window's
/// `suggestKey` reads it ("Café Örebro" is CO).
pub fn free_key(name: &str, taken: &[String]) -> String {
    gizai_core::projects::free_key(&crate::manage::bare(name), taken)
}

// ---- what the agents may do ----

/// What the agents may do without asking, each level with the one before it. Balanced is one more folder under the
/// Chief's Folders, set to read; Full speed is Claude Code's auto mode for every agent on Claude Code but the Chief. Both
/// are an agent's own settings, so each can be changed later.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Careful,
    Balanced,
    Auto,
}

/// The levels with the titles and lines they have on their own (`access_line` says what each does here).
pub const ACCESS: &[(Access, &str, &str)] = &[
    (Access::Careful, "Careful", "Agents edit files and run the commands of their role."),
    (Access::Balanced, "Balanced", "The Chief may also read everything in your projects folder."),
    (Access::Auto, "Full speed", "Agents on Claude Code also run commands without asking. It still stops risky ones."),
];

impl Access {
    pub fn key(self) -> &'static str {
        match self {
            Access::Careful => "careful",
            Access::Balanced => "balanced",
            Access::Auto => "auto",
        }
    }

    /// The level with this key; Careful for any other text.
    pub fn of(key: &str) -> Access {
        ACCESS.iter().map(|(a, _, _)| *a).find(|a| a.key() == key).unwrap_or(Access::Careful)
    }

    pub fn title(self) -> &'static str {
        ACCESS.iter().find(|(a, _, _)| *a == self).map(|(_, t, _)| *t).unwrap_or("")
    }
}

/// The projects folder as the Chief would get it, and why the agent form refuses it (check_agent_folders).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChiefFolder {
    pub path: String,
    pub problem: Option<String>,
}

/// A level's line, or why it can't be picked (`off`): Full speed needs Claude Code, Balanced a folder the Chief may have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessLine {
    pub line: String,
    pub off: bool,
}

pub fn access_line(level: Access, claude_code: bool, folder: Option<&ChiefFolder>) -> AccessLine {
    let on = |line: String| AccessLine { line, off: false };
    let off = |line: String| AccessLine { line, off: true };
    if level == Access::Auto && !claude_code {
        return off("Needs Claude Code, which isn't installed.".into());
    }
    if level != Access::Balanced {
        return on(ACCESS.iter().find(|(a, _, _)| *a == level).map(|(_, _, l)| l.to_string()).unwrap_or_default());
    }
    match folder {
        None => off("Needs a projects folder: pick one on the Projects step.".into()),
        Some(ChiefFolder { path, problem: Some(p) }) => off(format!("The Chief can't read {path}: {p}.")),
        Some(ChiefFolder { path, problem: None }) => on(format!("The Chief may also read everything in {path}.")),
    }
}

/// The level that holds for the one picked: the highest one under it that can be picked.
pub fn access_that_holds(picked: Access, claude_code: bool, folder: Option<&ChiefFolder>) -> Access {
    if picked == Access::Auto && claude_code {
        return Access::Auto;
    }
    if picked != Access::Careful && folder.is_some_and(|f| f.problem.is_none()) { Access::Balanced } else { Access::Careful }
}

// ---- the chat's first message ----

/// The most projects the first message lists by name.
const LISTED: usize = 20;

/// The chat's first message once Start has made projects, yours, word for word: the summary shows it, so nothing is sent
/// in your name unseen. It asks only for what the Chief can do: read its copies of the code, propose, plan cards.
/// `folder`: where the projects came from, and `readable` whether the Chief may read it.
pub fn first_message(folder: Option<&str>, projects: &[NewProject], readable: bool) -> String {
    let from = folder.filter(|f| !f.is_empty()).map(one_line);
    let mut lines = vec![format!("Hi! I just installed Hersir. It added these projects{}:", from.as_ref().map(|f| format!(" from {f}")).unwrap_or_default())];
    lines.extend(projects.iter().take(LISTED).map(|p| {
        let client = p.client.as_deref().filter(|c| !c.is_empty()).map(|c| format!(", for {}", one_line(c))).unwrap_or_default();
        format!("- {} ({}){client}", one_line(&p.name), p.key)
    }));
    if projects.len() > LISTED {
        lines.push(format!("- and {} more", projects.len() - LISTED));
    }
    lines.push(String::new());
    let mut ask = "Please read each project's README and CLAUDE.md in your copy of its code and propose a one-line goal for it. \
                   Then ask me what to build first, and put those cards on the board.".to_string();
    if let Some(f) = from.filter(|_| readable) {
        ask.push_str(&format!(" You may read everything else in {f} too."));
    }
    lines.push(ask);
    lines.join("\n")
}

// ---- the tools from Claude Code ----

/// Where an MCP server is: its command with its arguments, or its address (`serverWhere` in src/lib/mcp.ts).
pub fn server_where(s: &McpCandidate) -> String {
    if s.transport == "stdio" { std::iter::once(&s.command).chain(&s.args).cloned().collect::<Vec<_>>().join(" ") } else { s.url.clone() }
}

/// The longest name an MCP server may have (`gizai_core::mcp_servers`).
const NAME: usize = 64;

/// The name each server found in Claude Code is imported under, by its key: its own, or where that can't be used the
/// first free `<name>-2`, `<name>-3`. `existing` are the servers there are. Two found under one name (in two Claude Code
/// accounts) get a name each, in the order they are listed, whichever are ticked: the list shows the name it will have.
pub fn import_names(servers: &[McpCandidate], existing: &[String]) -> BTreeMap<String, String> {
    // with an id, as `name_problem` looks past the server without one: the new one
    let server = |name: &str| McpServer { id: name.to_string(), name: name.to_string(), ..McpServer::default() };
    let mut taken: Vec<McpServer> = existing.iter().map(|n| server(n)).collect();
    let mut names = BTreeMap::new();
    for s in servers {
        let name = free_name(&s.name, &taken);
        taken.push(server(&name));
        names.insert(s.key.clone(), name);
    }
    names
}

fn free_name(own: &str, taken: &[McpServer]) -> String {
    let own = trim(own);
    if name_problem(taken, own, "").is_none() {
        return own.to_string();
    }
    let base = allowed_name(own);
    if base != own && name_problem(taken, &base, "").is_none() {
        return base;
    }
    let mut n = 2;
    loop {
        let end = format!("-{n}");
        let name = format!("{}{end}", base.chars().take(NAME - end.len()).collect::<String>());
        // it always finds one, as there are fewer names taken than numbers
        if n > taken.len() + 10 || name_problem(taken, &name, "").is_none() {
            return name;
        }
        n += 1;
    }
}

/// A name from outside made into one an MCP server may have: "my server" → "my-server", "2fa" → "server-2fa".
fn allowed_name(own: &str) -> String {
    let mut name = String::new();
    for c in own.chars() {
        let c = if c.is_ascii_alphanumeric() || c == '_' { c } else { '-' };
        if !((c == '-' || c == '_') && name.ends_with(c)) {
            name.push(c);
        }
    }
    let name = name.trim_matches(['-', '_']);
    let name = if name.starts_with(|c: char| c.is_ascii_alphabetic()) { name.to_string() } else { format!("server-{name}") };
    name.chars().take(NAME).collect::<String>().trim_end_matches(['-', '_']).to_string()
}
