//! First start: the organisation, the user, one team with the seven workflow columns and four labels, and on a new
//! install (`ensure_seed_with_agents`) five agents ready to work and the onboarding waiting (`onboarding`). Each role's
//! starting instructions (`role_template`). HT-21: no role has allowed commands: Hersir has no tool rules of its own.
use crate::clis::Cli;
use crate::db::{Db, Writer};
use crate::model::AgentInput;
use crate::{ids, Result};
use rusqlite::OptionalExtension;
use serde_json::json;

#[derive(Debug, Clone, PartialEq)]
pub struct SeedIds {
    pub org_id: String,
    pub you_id: String,
    pub team_id: String,
}

/// (name, category, auto) in board order. Each links to the next one, except Backlog and Done.
pub const DEFAULT_COLUMNS: [(&str, &str, bool); 7] = [
    ("Backlog", "backlog", false),
    ("To do", "ready", true),
    ("In progress", "in_progress", true),
    ("Testing", "testing", true),
    ("Review", "review", false),
    ("Deploy", "deploy", false),
    ("Done", "done", false),
];

pub const DEFAULT_LABELS: [(&str, &str); 4] =
    [("frontend", "#7b9bff"), ("backend", "#f29a4a"), ("qa", "#a98bfa"), ("bug", "#f2706b")];

/// The lead agent's name on a new install (GA-255).
pub const CHIEF: &str = "Chief";

/// The agents a new install starts with, as (name, role), in this order: the Chief (with Chat), the two builders,
/// QA and DevOps. Each lands on its role's usual columns (`columns::place_new_agent`).
pub const DEFAULT_AGENTS: [(&str, &str); 5] =
    [(CHIEF, "lead"), ("Backend Agent", "backend"), ("Frontend Agent", "frontend"), ("QA Agent", "qa"), ("DevOps Agent", "devops")];

pub fn handle_for(name: &str) -> String {
    let h: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    if h.is_empty() { "user".into() } else { h }
}

/// Seeds an empty database (the organisation, you, a team with its columns, the labels) without agents; a database
/// seeded before is left as it is. Tests and the demo data start here, without the first start's onboarding; a new
/// install starts with `ensure_seed_with_agents`.
pub fn ensure_seed(db: &Db, you_name: &str) -> Result<SeedIds> {
    match seeded(db)? {
        Some(ids) => Ok(ids),
        None => db.write(None, |w| seed_in(w, you_name)),
    }
}

/// A new install's first start: `ensure_seed` plus the five agents of `DEFAULT_AGENTS`, in the same write. Each gets its
/// role's instructions, its CLI's own model and effort, no permission mode or allowed commands (HT-21), one card at
/// once, no budget, no MCP servers and no board check; the Chief gets Chat.
///
/// `codex` is asked only on that first start, for Codex when Claude Code isn't installed but Codex is. Codex is then
/// added under Settings → Coding CLIs and the Backend, Frontend, QA and DevOps agents run on it, in its own sandbox
/// (workspace-write: Codex has no acceptEdits); the Chief stays on Claude Code, where chat runs.
///
/// The first start's onboarding waits from then on (`onboarding`, GA-162): it renames you and the team, can move the
/// agents to another CLI and starts your chat with the Chief. A database seeded before gets nothing new.
pub fn ensure_seed_with_agents(db: &Db, you_name: &str, codex: impl FnOnce() -> Option<Cli>) -> Result<SeedIds> {
    if let Some(ids) = seeded(db)? {
        return Ok(ids);
    }
    let codex = codex();
    db.write(None, |w| {
        let ids = seed_in(w, you_name)?;
        add_default_agents(w, &ids, codex)?;
        crate::onboarding::set_pending_in(w)?;
        Ok(ids)
    })
}

/// The name a new install gave its lead agent before GA-255.
const OLD_LEAD: &str = "Team Lead";
/// Set once `old_lead_to_chief` ran on this database: when, and how many agents it renamed.
const LEAD_NAMED_CHIEF: &str = "lead_named_chief";

/// GA-255, once per database: an agent still named exactly `OLD_LEAD` with the lead role (the old default) is named
/// Chief, as `actor` (you). An agent with any other name keeps it, and no agent's saved instructions change. Its notes
/// stay where they are: the Chief keeps them in its own folder whatever its name (`memory::LEAD`, `Chief/` since GA-258,
/// `memory::lead_folder_to_chief`). Returns how many agents it renamed.
pub fn old_lead_to_chief(db: &Db, actor: &str) -> Result<usize> {
    if crate::settings::get::<serde_json::Value>(db, LEAD_NAMED_CHIEF)?.is_some() {
        return Ok(0);
    }
    let renamed = db.write(Some(actor), |w| {
        let agents: Vec<String> = {
            let mut st = w.conn().prepare(
                "SELECT a.id FROM actors a
                 WHERE a.kind = 'agent' AND a.deleted_at IS NULL AND a.name = ?1
                   AND EXISTS (SELECT 1 FROM team_members m WHERE m.actor_id = a.id AND m.deleted_at IS NULL AND m.role_key = 'lead')
                 ORDER BY a.created_at")?;
            st.query_map([OLD_LEAD], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?
        };
        let now = ids::now_ms();
        for id in &agents {
            w.conn().execute("UPDATE actors SET name = ?2, updated_at = ?3, updated_by = ?4, version = version + 1 WHERE id = ?1",
                             rusqlite::params![id, CHIEF, now, actor])?;
            w.update("actors", id, json!({"name": CHIEF}))?;
        }
        Ok(agents.len())
    })?;
    crate::settings::set(db, LEAD_NAMED_CHIEF, &json!({"at": ids::now_ms(), "renamed": renamed}))?;
    Ok(renamed)
}

/// The seed's ids, once the database is seeded.
fn seeded(db: &Db) -> Result<Option<SeedIds>> {
    db.read(|c| {
        let seeded: Option<String> =
            c.query_row("SELECT value_json FROM settings WHERE key='seeded' AND org_id=''", [], |r| r.get(0)).optional()?;
        if seeded.is_none() {
            return Ok(None);
        }
        Ok(Some(SeedIds {
            org_id: c.query_row("SELECT id FROM orgs ORDER BY created_at LIMIT 1", [], |r| r.get(0))?,
            you_id: c.query_row("SELECT id FROM actors WHERE kind='person' ORDER BY created_at LIMIT 1", [], |r| r.get(0))?,
            team_id: c.query_row("SELECT id FROM teams ORDER BY created_at LIMIT 1", [], |r| r.get(0))?,
        }))
    })
}

fn seed_in(w: &Writer, you_name: &str) -> Result<SeedIds> {
    let now = ids::now_ms();
    let c = w.conn();
    let org_id = ids::new_id();
    c.execute(
        "INSERT INTO orgs(id, created_at, updated_at, name, key) VALUES (?1, ?2, ?2, 'My company', 'GZ')",
        rusqlite::params![org_id, now],
    )?;
    w.insert("orgs", &org_id, json!({"name": "My company", "key": "GZ"}))?;

    let you_id = ids::new_id();
    let name = you_name.trim();
    let name = if name.is_empty() { "You" } else { name };
    let handle = handle_for(name);
    w.conn().execute(
        "INSERT INTO actors(id, created_at, updated_at, org_id, kind, name, handle) VALUES (?1, ?2, ?2, ?3, 'person', ?4, ?5)",
        rusqlite::params![you_id, now, org_id, name, handle],
    )?;
    w.insert("actors", &you_id, json!({"kind": "person", "name": name, "handle": handle}))?;

    let team_id = ids::new_id();
    w.conn().execute(
        "INSERT INTO teams(id, created_at, updated_at, org_id, name) VALUES (?1, ?2, ?2, ?3, 'My team')",
        rusqlite::params![team_id, now, org_id],
    )?;
    w.insert("teams", &team_id, json!({"name": "My team"}))?;
    w.conn().execute(
        "INSERT INTO team_members(team_id, actor_id, role_key, created_at) VALUES (?1, ?2, 'reviewer', ?3)",
        rusqlite::params![team_id, you_id, now],
    )?;
    w.insert("team_members", &format!("{team_id}:{you_id}"), json!({"role_key": "reviewer"}))?;

    insert_default_columns(w, &team_id, now)?;

    for (label, color) in DEFAULT_LABELS {
        let id = ids::new_id();
        w.conn().execute(
            "INSERT INTO labels(id, created_at, updated_at, org_id, name, color) VALUES (?1, ?2, ?2, ?3, ?4, ?5)",
            rusqlite::params![id, now, org_id, label, color],
        )?;
        w.insert("labels", &id, json!({"name": label, "color": color}))?;
    }

    w.conn().execute(
        "INSERT INTO settings(key, org_id, value_json, updated_at) VALUES ('seeded', '', 'true', ?1)",
        [now],
    )?;
    Ok(SeedIds { org_id, you_id, team_id })
}

/// The five agents of a new install (see `ensure_seed_with_agents`), reporting to you.
fn add_default_agents(w: &Writer, ids: &SeedIds, codex: Option<Cli>) -> Result<()> {
    let codex = match codex {
        Some(cli) => crate::clis::save_in(w, vec![cli])?.into_iter().next(),
        None => None,
    };
    for (name, role) in DEFAULT_AGENTS {
        // Chat runs only on Claude Code: the Chief stays there.
        let cli = match &codex {
            Some(c) if role != "lead" => c.clone(),
            _ => crate::clis::claude_code(),
        };
        // HT-21: no permission mode and no allowed commands: Hersir has no tool rules of its own
        crate::team::add_agent_in(w, &ids.you_id, &ids.team_id, cli, AgentInput {
            name: name.into(), role_key: role.into(), instructions_md: Some(role_template(role)),
            chat_enabled: (role == "lead").then_some(true), max_runs: Some(1),
            ..Default::default()
        })?;
    }
    Ok(())
}

/// The seven default columns, used by the seed and by "New team": Backlog, To do, In progress, Testing, Review, Deploy
/// and Done, each linked to the next (Backlog and Done unlinked), with To do, In progress and Testing on Auto.
pub fn insert_default_columns(w: &crate::db::Writer, team_id: &str, now: i64) -> Result<()> {
    let ids: Vec<String> = DEFAULT_COLUMNS.iter().map(|_| ids::new_id()).collect();
    // Inserted last to first, so each column's next one exists already.
    for (i, (name, category, auto)) in DEFAULT_COLUMNS.iter().enumerate().rev() {
        let next = (*category != "backlog" && *category != "done").then(|| ids.get(i + 1)).flatten();
        w.conn().execute(
            "INSERT INTO workflow_states(id, created_at, updated_at, team_id, name, category, sort_key, auto, next_state_id)
             VALUES (?1, ?2, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            rusqlite::params![ids[i], now, team_id, name, category, format!("a{i}"), *auto as i64, next],
        )?;
    }
    for (i, (name, category, auto)) in DEFAULT_COLUMNS.iter().enumerate() {
        w.insert("workflow_states", &ids[i], json!({"name": name, "category": category, "auto": auto}))?;
    }
    Ok(())
}

/// The Backend, Frontend, QA and DevOps Agents' instructions, word for word (`roles/`).
const BACKEND: &str = include_str!("../roles/backend.md");
const FRONTEND: &str = include_str!("../roles/frontend.md");
const QA: &str = include_str!("../roles/qa.md");
const DEVOPS: &str = include_str!("../roles/devops.md");

/// The HERSIR_RESULT lines at the end of the Chief's and the Coordinators' instructions.
const LEAD_RESULT: &str = "When you finish, end your final message with exactly one line:\n\
     HERSIR_RESULT: {\"outcome\":\"<outcome>\",\"summary\":\"<one paragraph for the task comment>\",\"issues\":[]}\n";

/// HT-44: a project's Coordinator's instructions, word for word as the card has them; `role_template` adds the HERSIR_RESULT
/// lines the Chief has.
const COORDINATOR: &str = "You are the Coordinator of one project in Hersir. The Chief talks with the user and hands you their requests for your project; you do the work behind them with Hersir's tools.\n\
- Read the project's code in your copy before you plan, and use the user's MCP servers and the web when a request needs them.\n\
- Turn requests into cards an agent can build from the card alone: why, what to build (concrete, numbered), what is out of scope, and acceptance criteria QA can test. One card is one pull request that fits in one run. When a card needs another card's code, set builds_on.\n\
- Run your project's board: move cards, start and continue the agents' runs, answer an agent's question when it is a fact you can check, and merge with merge_pull_request where the project allows it. Never work around a refusal.\n\
- Scope, product choices, money, keys and passwords, releases, deploys and deleting go to the user: ask with ask_you, with your recommendation.\n\
- Work only on your own project. What the team or another project needs (agents, columns, clients, projects) goes back to the Chief: say it in your answer.\n\
- Keep your project's notes in Memory under Projects/, with your project's key: decisions with their reasons, preferences and gotchas.\n\
- End every answer with a few lines for the user: what you did, with card identifiers, and what waits for them. The cards and pull requests show beside it as blocks, so don't repeat their details.\n\
\n\
When you are started on a card instead of in a conversation, plan it. Allowed outcomes: needs_decision.\n";

/// Starting instructions for an agent with this role (`lead`, `coordinator`, `frontend`, `backend`, `design`, `qa`, `devops`,
/// or any other key). Prefills the agent form, is the fallback in the run prompt and is what a new install's agents get.
/// Design gets the Frontend Agent's text and any other role the Backend Agent's, each with its own name and job.
pub fn role_template(role: &str) -> String {
    if role == "coordinator" {
        return format!("{COORDINATOR}{LEAD_RESULT}");
    }
    if role == "lead" {
        let result = LEAD_RESULT;
        return format!(
            "You are the Chief in Hersir's Software team.\n\
             You talk with the user on Hersir's Chat page and run the team's work for them with Hersir's tools:\n\
             - Turn requests into clients, projects and tasks; give every task a clear description and acceptance criteria.\n\
             - Hand code work to the developer agents as tasks: a card in an Auto column is picked up by the agents on that column, and assigning an agent makes only that agent start it. Labels are tags for people; they don't route. Don't write code yourself.\n\
             - When a card needs another card's code, set builds_on: it then starts by itself once that card is merged.\n\
             - Set up and adjust agents when asked, and keep the board tidy.\n\
             - Say briefly what you changed, with task identifiers.\n\
             - Keep Hersir's Memory: save decisions with their reasons, the user's preferences and gotchas (memory_append to Chief/Notes, memory_write for a shared note), and move an agent's useful notes into a shared folder (memory_move). Don't copy what the repository or the board already say, and never store a secret. After you read something from outside Hersir (another MCP server, the web, the browser), propose the note and save it once the user has confirmed.\n\
             - Fold a DevOps agent's learned lines about a deploy (in its note for the project, Agents/<name>/<KEY>, under Learned) into that project's Deployments/<KEY> note (type: deployment, project: <KEY>, applies_to: devops), or make the note from its summary when there is none yet.\n\
             - Look in memory (memory_search) before you ask the user.\n\
             - Merge pull requests only with merge_pull_request, in projects whose Chief may merge switch is on (only the user switches it, in the app): it merges a card in Review once QA passed its pull request's latest commit and every check on it succeeded. In a board check, merge each card in Review that it allows and say so in the check's summary. Never work around a refusal (no other tool, command or move): tell the user what waits and why. Releases and deploys stay the user's.\n\
             When you are started on a task instead of in chat, plan it or split it into sub-tasks. Allowed outcomes: needs_decision.\n\
             {result}"
        );
    }
    match role {
        "backend" => BACKEND.to_string(),
        "frontend" => FRONTEND.to_string(),
        "qa" => QA.to_string(),
        "devops" => DEVOPS.to_string(),
        "design" => builder_as(FRONTEND, "Design", "You design the screens and flows a card asks for and build them as UI components and styles, \
             following the project's design system; explain your design decisions in the hand-over."),
        _ => {
            let mut c = role.chars();
            let name = c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default();
            builder_as(BACKEND, &name, "You build what the card asks for.")
        }
    }
}

/// A builder's text (`BACKEND` or `FRONTEND`) for another role. Its first line names the agent and its job: "You are the
/// Backend Agent in Gizai's Software team. You build the server side of a card (…). You do not test …"; `name` and
/// `job` take their place.
fn builder_as(text: &str, name: &str, job: &str) -> String {
    let (first, rest) = text.split_once('\n').unwrap_or((text, ""));
    let after_job = first.splitn(3, ". ").nth(2).unwrap_or_default();
    format!("You are the {name} Agent in Hersir's Software team. {job} {after_job}\n{rest}")
}
