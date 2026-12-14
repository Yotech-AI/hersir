//! HT-44: each project's Coordinator. One fixed agent per project (role `coordinator`, named "<KEY> Coordinator", in the
//! project's team), made by Hersir as it makes the Chief: when a project is made, once on upgrade for every project that
//! isn't archived (`ensure_all`), and when a project comes back from archived (`ensure`). Its settings name its project
//! (`agent_configs.coordinator_of`, migration 0031). It is fixed: it isn't deleted, keeps its role and works on no column
//! (`team`, `columns`, and the triggers of 0031); like the Chief it may end a run on a card only with needs_decision
//! (`workflow`). When its project is archived it takes no more work (`takes_work`).
//!
//! It has one chat thread of its own (`thread`), with its own session, queue and costs: never the main chat, and never in
//! Earlier chats or the search (`chat`, `search`).
use crate::db::{Db, Writer};
use crate::model::AgentInput;
use crate::team::Member;
use crate::{Error, Result, ids};
use rusqlite::{Connection, OptionalExtension};

/// The role of a project's Coordinator.
pub const ROLE: &str = "coordinator";

/// The heading the Team page lists the Coordinators under, after the board's agents.
pub const HEADING: &str = "Coordinators";

/// A Coordinator's name: "<KEY> Coordinator", like "HT Coordinator".
pub fn name_for(key: &str) -> String {
    format!("{key} Coordinator")
}

/// The Coordinator of the project `project_id`, if it has one.
pub fn of(db: &Db, project_id: &str) -> Result<Option<Member>> {
    db.read(|c| {
        Ok(c.query_row(&format!("{} WHERE a.kind='agent' AND g.coordinator_of=?1 AND m.deleted_at IS NULL AND a.deleted_at IS NULL LIMIT 1",
                                crate::team::MEMBER_SELECT), [project_id], crate::team::member_row).optional()?)
    })
}

/// HT-47: `of` on a connection that is open already (an agent's question on a card goes to its project's Coordinator).
pub(crate) fn member_in(c: &Connection, project_id: &str) -> Result<Option<Member>> {
    Ok(c.query_row(&format!("{} WHERE a.kind='agent' AND g.coordinator_of=?1 AND m.deleted_at IS NULL AND a.deleted_at IS NULL LIMIT 1",
                            crate::team::MEMBER_SELECT), [project_id], crate::team::member_row).optional()?)
}

/// The id of the Coordinator of `project_id`, on a connection that is open already.
pub(crate) fn of_in(c: &Connection, project_id: &str) -> Result<Option<String>> {
    Ok(c.query_row("SELECT actor_id FROM agent_configs WHERE coordinator_of=?1", [project_id], |r| r.get(0)).optional()?)
}

/// The project the agent `agent_id` coordinates; None for every agent but a Coordinator.
pub fn project_of(db: &Db, agent_id: &str) -> Result<Option<String>> {
    db.read(|c| project_of_in(c, agent_id))
}

/// `project_of` on a connection that is open already.
pub(crate) fn project_of_in(c: &Connection, agent_id: &str) -> Result<Option<String>> {
    Ok(c.query_row("SELECT coordinator_of FROM agent_configs WHERE actor_id=?1", [agent_id], |r| r.get::<_, Option<String>>(0))
        .optional()?.flatten())
}

/// When `agent_id` is a Coordinator: its name and its project's key, for a refusal that names them.
pub(crate) fn named_in(c: &Connection, agent_id: &str) -> Result<Option<(String, String)>> {
    Ok(c.query_row(
        "SELECT a.name, p.key FROM agent_configs g JOIN actors a ON a.id = g.actor_id JOIN projects p ON p.id = g.coordinator_of
          WHERE g.actor_id=?1", [agent_id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
}

/// Every Coordinator, as (project id, agent id), in the order they were made.
pub fn all(db: &Db) -> Result<Vec<(String, String)>> {
    db.read(|c| {
        let mut st = c.prepare(
            "SELECT g.coordinator_of, g.actor_id FROM agent_configs g JOIN actors a ON a.id = g.actor_id
              WHERE g.coordinator_of IS NOT NULL AND a.deleted_at IS NULL ORDER BY g.created_at, a.rowid")?;
        Ok(st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?)
    })
}

/// Whether the project `project_id` gives its Coordinator work: it is there and isn't archived.
pub fn takes_work(db: &Db, project_id: &str) -> Result<bool> {
    db.read(|c| {
        Ok(c.query_row("SELECT status FROM projects WHERE id=?1 AND deleted_at IS NULL", [project_id], |r| r.get::<_, String>(0))
            .optional()?.is_some_and(|s| s != "archived"))
    })
}

/// Why a role can't be given: `coordinator` is Hersir's to give, to the agent it makes for a project.
pub(crate) fn role_taken(role: &str) -> Option<String> {
    (role == ROLE).then(|| "coordinator is the role of a project's Coordinator, which Hersir makes for each project: pick another role".to_string())
}

/// Makes the Coordinator of `project_id` when it has none and isn't archived (`ensure_in`), as `actor`. Returns the new
/// agent's id, or None when nothing was made.
pub fn ensure(db: &Db, actor: &str, project_id: &str) -> Result<Option<String>> {
    db.write(Some(actor), |w| ensure_in(w, actor, project_id))
}

/// Once on upgrade, and at every start after (it makes none twice): every project that isn't archived or deleted and has no
/// Coordinator gets one (`ensure_in`), and a Coordinator follows its project to the team it is in now. Returns how many
/// it made.
pub fn ensure_all(db: &Db, actor: &str) -> Result<usize> {
    let projects: Vec<String> = db.read(|c| {
        let mut st = c.prepare("SELECT id FROM projects WHERE deleted_at IS NULL ORDER BY created_at, rowid")?;
        Ok(st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<Vec<_>>>()?)
    })?;
    let mut made = 0;
    for p in projects {
        if ensure(db, actor, &p)?.is_some() {
            made += 1;
        }
    }
    Ok(made)
}

/// `ensure` inside a write. A project that has a Coordinator keeps it, and it moves along to the project's team when the
/// project moved. One that is archived, deleted or has no team gets none. A new Coordinator is "<KEY> Coordinator", with
/// role coordinator and its role's instructions and allowed commands, in the project's team (else the first team), on no
/// column, on the Chief's Runs on, model, effort and permission mode (the built-in Claude Code without a Chief), one card
/// at once, with Chat off.
pub(crate) fn ensure_in(w: &Writer, actor: &str, project_id: &str) -> Result<Option<String>> {
    let c = w.conn();
    let project: Option<(String, Option<String>, String)> = c.query_row(
        &format!("SELECT key, COALESCE(team_id, {}), status FROM projects WHERE id=?1 AND deleted_at IS NULL", crate::projects::FIRST_TEAM),
        [project_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?;
    let Some((key, team, status)) = project else { return Ok(None) };
    if let Some(agent) = of_in(c, project_id)? {
        if let Some(team) = team {
            follow_team(w, &agent, &team)?;
        }
        return Ok(None);
    }
    let Some(team) = team.filter(|_| status != "archived") else { return Ok(None) };
    let chief = crate::team::chat_agent_in(c)?;
    let cli = match chief.as_ref().and_then(|m| m.adapter.clone()) {
        Some(id) => crate::clis::list_in(c)?.into_iter().find(|x| x.id == id).unwrap_or_else(crate::clis::claude_code),
        None => crate::clis::claude_code(),
    };
    let same_cli = chief.as_ref().is_some_and(|m| m.adapter.as_deref() == Some(cli.id.as_str()));
    let modes = crate::clis::permission_modes(&cli.kind);
    let permission_mode = chief.as_ref().filter(|_| same_cli).and_then(|m| m.permission_mode.clone())
        .filter(|m| modes.contains(&m.as_str()))
        .unwrap_or_else(|| if cli.kind == "claude_code" { "acceptEdits".into() } else { String::new() });
    let input = AgentInput {
        name: name_for(&key), role_key: ROLE.into(), adapter: cli.id.clone(),
        instructions_md: Some(crate::seed::role_template(ROLE)), allowed_tools: crate::seed::role_tools(ROLE), permission_mode,
        model: chief.as_ref().filter(|_| same_cli).and_then(|m| m.model.clone()),
        effort: chief.as_ref().filter(|_| same_cli).and_then(|m| m.effort.clone()),
        chat_enabled: Some(false), max_runs: Some(1),
        ..Default::default()
    };
    let id = crate::team::add_coordinator_in(w, actor, &team, cli, &input)?;
    let n = c.execute("UPDATE agent_configs SET coordinator_of=?2 WHERE actor_id=?1 AND coordinator_of IS NULL", rusqlite::params![id, project_id])?;
    if n == 0 {
        return Err(Error::Invalid(format!("{key}'s Coordinator couldn't be linked to its project")));
    }
    w.update("agent_configs", &id, serde_json::json!({"coordinatorOf": project_id}))?;
    Ok(Some(id))
}

/// A Coordinator follows its project to the team `team_id` (a project moved to another team, GA-225).
fn follow_team(w: &Writer, agent: &str, team_id: &str) -> Result<()> {
    let c = w.conn();
    let now: Option<String> = c.query_row("SELECT team_id FROM team_members WHERE actor_id=?1 AND deleted_at IS NULL ORDER BY created_at LIMIT 1",
                                          [agent], |r| r.get(0)).optional()?;
    if now.as_deref() == Some(team_id) {
        return Ok(());
    }
    match now {
        Some(from) => {
            c.execute("UPDATE team_members SET team_id=?3 WHERE team_id=?1 AND actor_id=?2", rusqlite::params![from, agent, team_id])?;
        }
        None => {
            c.execute("INSERT INTO team_members(team_id, actor_id, role_key, is_lead, created_at) VALUES (?1, ?2, ?3, 0, ?4)",
                      rusqlite::params![team_id, agent, ROLE, ids::now_ms()])?;
        }
    }
    w.update("team_members", &format!("{team_id}:{agent}"), serde_json::json!({"role_key": ROLE, "team": team_id}))
}

/// The title of a Coordinator's own chat thread: its name.
fn thread_title(c: &Connection, project_id: &str) -> Result<String> {
    let key: String = c.query_row("SELECT key FROM projects WHERE id=?1", [project_id], |r| r.get(0)).optional()?
        .ok_or_else(|| Error::NotFound(format!("project {project_id}")))?;
    Ok(name_for(&key))
}

/// The chat thread of the Coordinator of `project_id`, made the first time it is needed, by `actor`. Returns its id.
/// Refused when the project has no Coordinator.
pub fn thread(db: &Db, actor: &str, project_id: &str) -> Result<String> {
    if let Some(id) = thread_id(db, project_id)? {
        return Ok(id);
    }
    db.write(Some(actor), |w| {
        let c = w.conn();
        if let Some(id) = thread_in(c, project_id)? {
            return Ok(id);
        }
        let agent = of_in(c, project_id)?.ok_or_else(|| Error::NotFound(format!("the Coordinator of project {project_id}")))?;
        let title = thread_title(c, project_id)?;
        let (id, now) = (ids::new_id(), ids::now_ms());
        c.execute(
            "INSERT INTO chat_threads(id, created_at, updated_at, created_by, updated_by, org_id, agent_actor_id, title, coordinator_of)
             VALUES (?1, ?2, ?2, ?3, ?3, ?4, ?5, ?6, ?7)",
            rusqlite::params![id, now, actor, crate::util::org_id(c)?, agent, title, project_id],
        )?;
        w.insert("chat_threads", &id, serde_json::json!({"agent": agent, "title": title, "coordinatorOf": project_id}))?;
        Ok(id)
    })
}

/// The id of the Coordinator's thread of `project_id`, when it was made.
pub fn thread_id(db: &Db, project_id: &str) -> Result<Option<String>> {
    db.read(|c| thread_in(c, project_id))
}

fn thread_in(c: &Connection, project_id: &str) -> Result<Option<String>> {
    Ok(c.query_row("SELECT id FROM chat_threads WHERE coordinator_of=?1 AND deleted_at IS NULL", [project_id], |r| r.get(0)).optional()?)
}

/// HT-45: the key in the meta of a message in a Coordinator's thread that came from the main chat: the Chief's hand-over
/// (its hand_to_coordinator), your answer to what the Coordinator asked (Waiting for you), or Hersir's message after your
/// decisions on its calls. The turn that answers such a message posts its answer in the main chat; a turn on messages
/// without it (yours in its own thread, HT-48) posts nothing there.
pub const HANDED: &str = "handed";

/// HT-45: the key in a hand-over's meta that lists the files the user added to their message, which the Coordinator may read
/// and attach (hand_to_coordinator's `files`).
pub const HANDED_FILES: &str = "files";

/// HT-45: the meta of a message handed on from the main chat (`HANDED`), with the files it carries (`HANDED_FILES`, left out
/// with none), and `more` (an answer's `answers`, say) merged in.
pub fn handed_meta(files: &[String], more: Option<&serde_json::Value>) -> serde_json::Value {
    let mut meta = more.and_then(|m| m.as_object()).cloned().unwrap_or_default();
    meta.insert(HANDED.into(), serde_json::Value::Bool(true));
    if !files.is_empty() {
        meta.insert(HANDED_FILES.into(), serde_json::json!(files));
    }
    serde_json::Value::Object(meta)
}

/// HT-45: what the meta of a Coordinator's message in the main chat says it is about (`kind`), with its project's key and its
/// own thread: `{"kind": "coordinator", "project": "<KEY>", "thread": "<id>"}`. Its answer has it, the tool messages of its
/// blocks under it, and the note of a turn that didn't answer.
pub const MAIN_CHAT_KIND: &str = "coordinator";

/// HT-45: the key of the project whose Coordinator wrote the message `meta` belongs to in the main chat (`MAIN_CHAT_KIND`).
pub fn answered_in_main(meta: Option<&serde_json::Value>) -> Option<&str> {
    meta.filter(|m| m.get("kind").and_then(serde_json::Value::as_str) == Some(MAIN_CHAT_KIND))?.get("project")?.as_str()
}

/// HT-45: whether a message's meta says it came from the main chat (`HANDED`).
pub fn is_handed(meta: Option<&serde_json::Value>) -> bool {
    meta.and_then(|m| m.get(HANDED)).and_then(serde_json::Value::as_bool).unwrap_or(false)
}

/// HT-45: the files a handed message carries (`HANDED_FILES`), by path; none for any other message.
pub fn handed_files(meta: Option<&serde_json::Value>) -> Vec<String> {
    meta.filter(|m| is_handed(Some(m))).and_then(|m| m.get(HANDED_FILES)).and_then(serde_json::Value::as_array)
        .map(|l| l.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

/// HT-18: the key in a hand-over's meta that names the tool from outside Hersir the Chief's answer used before it handed the
/// work on (hand_to_coordinator), like `{"outside": "WebSearch"}`: the Coordinator's answer to it starts marked with that tool,
/// as the request may carry what the tool returned, so what the Coordinator does in that answer waits for your Approve.
pub const HANDED_OUTSIDE: &str = "outside";

/// HT-18: the tool from outside Hersir a handed message carries (`HANDED_OUTSIDE`); None for any other message.
pub fn handed_outside(meta: Option<&serde_json::Value>) -> Option<String> {
    meta.filter(|m| is_handed(Some(m)))?.get(HANDED_OUTSIDE)?.as_str().filter(|t| !t.is_empty()).map(str::to_string)
}

/// HT-48: the newest message to the Coordinator in its thread `thread_id` (role user: the Chief's hand-over, yours, Hersir's),
/// with its meta: the request its turn works on while one runs there. None in a thread without one.
pub fn last_request(db: &Db, thread_id: &str) -> Result<Option<(String, Option<serde_json::Value>)>> {
    db.read(|c| {
        let row: Option<(Option<String>, Option<String>)> = c.query_row(
            "SELECT body_md, meta_json FROM chat_messages WHERE thread_id=?1 AND role='user' AND deleted_at IS NULL ORDER BY rowid DESC LIMIT 1",
            [thread_id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        Ok(row.map(|(body, meta)| (body.unwrap_or_default(), meta.and_then(|m| serde_json::from_str(&m).ok()))))
    })
}

/// HT-47: the meta `kind` of Hersir's request in a Coordinator's thread for its board check on the heartbeat (the app's
/// `chat::start_check`), with the check's run (`{"kind": "board_check", "run": "<id>"}`).
pub const CHECK_KIND: &str = "board_check";

/// HT-47: the meta `kind` of Hersir's request in a Coordinator's thread for its look at an agent's question (the app's
/// `chat::question_once`), with its run and the run that asked (`{"kind": "question", "run": "<id>", "asked": "<id>"}`).
pub const QUESTION_KIND: &str = "question";

/// HT-47: whether a message's meta says it is Hersir's request for a board check or a look at a question (`CHECK_KIND`,
/// `QUESTION_KIND`): a message of role user that neither you nor the Chief wrote.
pub fn is_hersirs_request(meta: Option<&serde_json::Value>) -> bool {
    matches!(meta.and_then(|m| m.get("kind")).and_then(serde_json::Value::as_str), Some(CHECK_KIND | QUESTION_KIND))
}

/// HT-47: the run of Hersir's request (`is_hersirs_request`): the board check's or the look's own run.
pub fn hersirs_request_run(meta: Option<&serde_json::Value>) -> Option<&str> {
    meta.filter(|m| is_hersirs_request(Some(m)))?.get("run")?.as_str()
}

/// HT-48: how the Chief's hand-over starts (`hand_to_coordinator`'s message): the Projects tab leaves it out of the request's line.
pub const FROM_THE_CHIEF: &str = "From the Chief:";

/// HT-48: the first line of a request, as the Projects tab shows it after "Coordinator working on:": without the "From the
/// Chief:" a hand-over starts with, without Markdown's heading and list marks, at most `REQUEST_LINE_MAX` characters (an
/// ellipsis after a cut).
pub fn request_line(body: &str) -> String {
    let body = body.trim_start();
    let body = body.strip_prefix(FROM_THE_CHIEF).unwrap_or(body);
    let line = body.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
    let line = line.trim_start_matches(['#', '-', '*', '>', ' ']).trim();
    if line.chars().count() <= REQUEST_LINE_MAX {
        return line.to_string();
    }
    let cut: String = line.chars().take(REQUEST_LINE_MAX - 1).collect();
    format!("{}…", cut.trim_end())
}

/// HT-48: the most characters of a request's line (`request_line`).
pub const REQUEST_LINE_MAX: usize = 120;

/// The project whose Coordinator's thread `thread_id` is; None for the Chief's chats.
pub fn thread_project(db: &Db, thread_id: &str) -> Result<Option<String>> {
    db.read(|c| thread_project_in(c, thread_id))
}

/// `thread_project` on a connection that is open already.
pub(crate) fn thread_project_in(c: &Connection, thread_id: &str) -> Result<Option<String>> {
    Ok(c.query_row("SELECT coordinator_of FROM chat_threads WHERE id=?1", [thread_id], |r| r.get::<_, Option<String>>(0))
        .optional()?.flatten())
}
