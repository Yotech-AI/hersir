//! Tools that only look: compact JSON the model can scan, never whole tables of text.
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

use gizai_core::model::{FileRow, Task, TaskFilter};
use gizai_agents::libreoffice::LibreOffice;
use gizai_core::usage::{self, CardTime};
use gizai_core::{clients, comments, docs, files, ids, projects, runs, tasks, team, users};
use serde_json::{Value, json};

use super::{Args, Cx, err, resolve, ymd};

/// The run time limit (Settings → Runs) in ms: an interrupted run counts at most this, as on the project's
/// Time tracking tab (GA-331).
fn max_run_ms(cx: &Cx) -> i64 {
    i64::try_from(crate::runs::get_settings(cx.st).max_run_minutes).unwrap_or(i64::MAX / 60_000).saturating_mul(60_000)
}

/// get_task's agent_time (GA-332): what the agents' runs on the card took at `now`, over all of its runs, as its row on
/// the project's Time tracking tab counts them (`usage::card_times`).
fn agent_time(c: Option<&CardTime>, now: i64) -> Value {
    json!({
        "runs": c.map_or(0, |c| c.runs), "minutes": c.map_or(0, |c| usage::agent_minutes(c, now)),
        "working_now": c.is_some_and(|c| c.running_since.is_some()),
        "input_tokens": c.map_or(0, |c| c.input_tokens), "output_tokens": c.map_or(0, |c| c.output_tokens),
    })
}

fn task_line(t: &Task) -> Value {
    let mut v = json!({
        "task": t.identifier, "title": t.title, "project": t.project_name, "column": t.state_name, "priority": t.priority,
        "assignee": t.assignee_name, "labels": t.labels.iter().map(|l| l.name.clone()).collect::<Vec<_>>(), "hold": t.hold,
        "testing": t.testing,
    });
    if let Some(at) = t.archived_at {
        v["archived"] = json!(true);
        v["archived_on"] = json!(ymd(at));
        v["archived_by"] = json!(t.archived_by);
    }
    // GA-111: a person does it by hand, so no agent takes it
    if t.by_hand {
        v["by_hand"] = json!(true);
    }
    // GA-228: it builds on these cards, which aren't merged yet: no agent takes it until they are
    if !t.waits_for.is_empty() {
        v["waits_for"] = json!(t.waits_for);
    }
    v
}

/// A file on a client, project or task larger than this isn't copied into the Chief's folder (GA-207).
const LEAD_COPY_MAX_BYTES: i64 = 100 << 20;

/// One copy into the Chief's folder at a time: two calls at once would both write the same copy, and the second
/// can't open it (a copy is read-only, as its blob is).
static LEAD_COPYING: Mutex<()> = Mutex::new(());

/// The files of a client, project or task, each with `path`: a copy in the Chief's own folder to read with Read
/// (`chat::lead_file_path`, GA-207), made off the async threads the first time and reused after that. A file larger
/// than 100 MB isn't copied (`note`), and one that can't be copied says why (`error`): both have no path, and the
/// other files still come. A file that gets a readable copy and is copied also has `readable_path` (`crate::readable`):
/// its text as Markdown beside the copy for a Word, Excel, PowerPoint, OpenDocument or RTF file (GA-310), a PDF
/// LibreOffice made for a Pages, Keynote, Numbers, .doc or .ppt file (GA-311); or `readable_error`, why there is none.
async fn file_lines(cx: &Cx<'_>, list: Vec<FileRow>) -> Vec<Value> {
    if list.is_empty() {
        return vec![];
    }
    let (data, dir, lo) = (cx.st.data_dir.clone(), crate::chat::lead_files_dir(cx.st), cx.st.libreoffice.clone());
    let rows = list.clone();
    let copied = tokio::task::spawn_blocking(move || {
        let _one = LEAD_COPYING.lock().unwrap_or_else(|e| e.into_inner());
        rows.iter().map(|f| file_line(&data, &dir, &lo, f)).collect::<Vec<_>>()
    }).await;
    copied.unwrap_or_else(|e| list.iter().map(|f| {
        let mut v = file_json(f);
        v["error"] = json!(format!("couldn't be copied into your folder: {e}"));
        v
    }).collect())
}

/// One file's line for `file_lines`, with its copy in `dir` (made when it isn't there yet), and its readable copy
/// (a PDF one made by LibreOffice, `lo`).
fn file_line(data: &Path, dir: &Path, lo: &LibreOffice, f: &FileRow) -> Value {
    let mut v = file_json(f);
    if f.size_bytes > LEAD_COPY_MAX_BYTES {
        v["note"] = json!("larger than 100 MB: not copied");
        return v;
    }
    match files::copy_out(data, f, dir) {
        Ok(p) => {
            v["path"] = json!(p.display().to_string());
            // made when it is missing, so also for a file copied before readable copies existed
            if crate::readable::has_readable(&f.name) {
                match crate::readable::ensure(lo, &f.name, &p) {
                    Ok(text) => v["readable_path"] = json!(text.display().to_string()),
                    Err(why) => v["readable_error"] = json!(why),
                }
            }
        }
        Err(e) => v["error"] = json!(if files::blob_path(data, &f.sha256).is_file() {
            format!("couldn't be copied into your folder: {e}")
        } else {
            "couldn't be copied into your folder: its stored file is missing from Hersir's data folder".to_string()
        }),
    }
    v
}

/// A file's line before its copy is made: no path yet.
fn file_json(f: &FileRow) -> Value {
    json!({"id": f.id, "name": f.name, "mime": f.mime, "size_bytes": f.size_bytes, "added": ymd(f.created_at), "path": null})
}

fn usd(micros: i64) -> f64 {
    (micros as f64 / 10_000.0).round() / 100.0
}

/// GA-344: board_changes, Claude Desktop's own (`super::BOARD_CHANGES`): what changed on the board since `since`, a
/// counter an earlier call returned (`gizai_core::feed::since`). It needs only the database, so no actor or chat.
/// GA-345: in the names of the view's contract (`apps`): `seq`, the counter now (view_read's `seq` too), and `cards`, the
/// identifiers of the cards that changed; then `board` and `reload` as before.
pub(crate) fn board_changes(st: &crate::AppState, a: &Args) -> Result<Value, String> {
    let since = a.int("since")?;
    let c = gizai_core::feed::since(&st.db, since).map_err(err)?;
    Ok(json!({"seq": c.counter, "cards": c.tasks, "board": c.board, "reload": c.reload}))
}

pub(crate) fn overview(cx: &Cx) -> Result<Value, String> {
    let db = cx.db();
    let you = users::list(db).map_err(err)?.into_iter().find(|p| p.id == cx.st.you_id);
    let clients = clients::list(db).map_err(err)?;
    let projects = projects::list(db).map_err(err)?;
    let all = tasks::list(db, &TaskFilter::default()).map_err(err)?;
    let mut by_column: BTreeMap<String, i64> = BTreeMap::new();
    for t in &all {
        *by_column.entry(t.state_name.clone()).or_default() += 1;
    }
    let live = crate::runs::live(cx.st);
    let agents: Vec<Value> = team::all_agents(db).map_err(err)?.into_iter().map(|(_, m)| json!({
        "name": m.name, "role": m.role_key, "status": m.status, "working": live.iter().any(|r| r.agent_id == m.actor_id), "chat": m.chat_enabled,
    })).collect();
    Ok(json!({
        "today": ymd(ids::now_ms()),
        "you": you.map(|p| json!({"name": p.name, "email": p.email})),
        "clients": clients.len(),
        "projects": projects.iter().filter(|p| p.status == "active").take(30).map(|p| json!({
            "key": p.key, "name": p.name, "client": p.client_name, "open_tasks": p.open_tasks, "repo": p.repo_path.is_some()})).collect::<Vec<_>>(),
        "tasks_by_column": by_column,
        "waiting": crate::waiting::count(cx.st)?,
        "waiting_items": waiting_items(cx)?,
        "agents": agents,
        "runs_working_now": live.len(),
    }))
}

/// HT-7: what the Chief asked the user in the chat that still waits for their answer, newest first. HT-81: each with its id (for
/// close_ask), and with the caller's own asks that still wait wherever they were asked: a Coordinator's in its own thread.
fn waiting_items(cx: &Cx) -> Result<Vec<Value>, String> {
    let mut items = gizai_core::chat::waiting_items(cx.db()).map_err(err)?;
    for own in gizai_core::chat::waiting_items_of(cx.db(), cx.actor).map_err(err)? {
        if !items.iter().any(|i| i.id == own.id) {
            items.push(own);
        }
    }
    items.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(items.into_iter().map(|i| json!({
        "id": i.id, "title": i.ask.title, "kind": i.ask.kind, "tasks": i.ask.tasks, "since": ymd(i.created_at),
    })).collect())
}

/// HT-13: read_waiting (read_inbox, its old name, still works): what waits for the user: the cards that need them
/// (`items`) and what the Chief asked them (`waiting_items`). Its calls that wait for an Approve aren't listed: only the
/// user decides on those (docs/agent-tools.md).
pub(crate) fn waiting(cx: &Cx) -> Result<Value, String> {
    let items: Vec<Value> = tasks::needs_you(cx.db(), &cx.st.you_id).map_err(err)?.iter().map(|t| json!({
        "task": t.identifier, "title": t.title, "project": t.project_name, "column": t.state_name,
        // HT-86: a card in Review on a conflict's hold waits for review: its Coordinator sends it back to QA
        "why": if t.hold.is_some() && !t.with_lead && !t.held_for_conflict() { "on hold" } else { "waiting for your review" },
        "hold": t.hold, "reason": t.hold_reason, "assignee": t.assignee_name,
    })).collect();
    Ok(json!({"count": items.len(), "items": items, "waiting_items": waiting_items(cx)?}))
}

pub(crate) fn list_clients(cx: &Cx, a: &Args) -> Result<Value, String> {
    let status = a.opt("status");
    let list: Vec<Value> = clients::list(cx.db()).map_err(err)?.into_iter()
        .filter(|c| status.as_ref().is_none_or(|s| &c.status == s))
        .map(|c| json!({"id": c.id, "name": c.name, "kind": c.kind, "city": c.city, "email": c.email, "main_contact": c.main_contact,
                        "status": c.status, "projects": c.projects, "open_tasks": c.open_tasks}))
        .collect();
    Ok(json!({"count": list.len(), "clients": list}))
}

pub(crate) async fn get_client(cx: &Cx<'_>, a: &Args) -> Result<Value, String> {
    let c = resolve::client(cx, &a.req("client")?)?;
    let contacts: Vec<Value> = clients::contacts(cx.db(), &c.id).map_err(err)?.into_iter()
        .map(|k| json!({"name": k.name, "role": k.role, "email": k.email, "phone": k.phone, "primary": k.is_primary})).collect();
    let projects: Vec<Value> = projects::list(cx.db()).map_err(err)?.into_iter().filter(|p| p.client_id.as_deref() == Some(&c.id))
        .map(|p| json!({"key": p.key, "name": p.name, "status": p.status, "open_tasks": p.open_tasks})).collect();
    let files = file_lines(cx, files::list(cx.db(), "client", &c.id).map_err(err)?).await;
    Ok(json!({"client": {
        "id": c.id, "name": c.name, "legal_name": c.legal_name, "kind": c.kind, "status": c.status, "email": c.email, "phone": c.phone,
        "website": c.website, "street": c.street, "postal_code": c.postal_code, "city": c.city, "country": c.country,
        "vat_number": c.vat_number, "coc_number": c.coc_number, "iban": c.iban, "payment_terms_days": c.payment_terms_days, "notes_md": c.notes_md,
    }, "contacts": contacts, "projects": projects, "files": files}))
}

pub(crate) fn list_projects(cx: &Cx, a: &Args) -> Result<Value, String> {
    let client = match a.opt("client") { Some(c) => Some(resolve::client(cx, &c)?.id), None => None };
    let status = a.opt("status");
    let list: Vec<Value> = projects::list(cx.db()).map_err(err)?.into_iter()
        .filter(|p| client.as_ref().is_none_or(|c| p.client_id.as_ref() == Some(c)))
        .filter(|p| status.as_ref().is_none_or(|s| &p.status == s))
        .map(|p| json!({"id": p.id, "key": p.key, "name": p.name, "client": p.client_name, "status": p.status, "repo_path": p.repo_path,
                        "open_tasks": p.open_tasks, "done_tasks": p.done_tasks, "test_runs_at_once": p.test_runs_at_once,
                        // GA-225: the team whose board its cards are on
                        "team": p.team_name,
                        // HT-155: its website and what its page said (never its icon)
                        "website_url": p.website_url, "site": site_json(p.site.as_ref())}))
        .collect();
    Ok(json!({"count": list.len(), "projects": list}))
}

/// HT-155: what a project's website said, for the tools: its title, description, site name and error. Never its icon's data.
fn site_json(site: Option<&gizai_core::site::ProjectSite>) -> Value {
    match site {
        Some(s) => json!({"title": s.title, "description": s.description, "site_name": s.site_name, "error": s.error}),
        None => Value::Null,
    }
}

pub(crate) async fn get_project(cx: &Cx<'_>, a: &Args) -> Result<Value, String> {
    let p = resolve::project(cx, &a.req("project")?)?;
    let mut by_column: BTreeMap<String, i64> = BTreeMap::new();
    for t in tasks::list(cx.db(), &TaskFilter { project_id: Some(p.id.clone()), open_only: false }).map_err(err)? {
        *by_column.entry(t.state_name).or_default() += 1;
    }
    let docs: Vec<Value> = docs::list(cx.db(), &p.id).map_err(err)?.into_iter()
        .map(|d| json!({"title": d.title, "version": d.current_version, "updated": ymd(d.updated_at)})).collect();
    let files = file_lines(cx, files::list(cx.db(), "project", &p.id).map_err(err)?).await;
    // GA-332: what its agents' runs took over all its cards (archived ones too), as its Time tracking tab adds them up,
    // and per card in Done that had runs, to estimate new cards from
    let tt = usage::time_tracking(cx.db(), &p.id, max_run_ms(cx), ids::now_ms()).map_err(err)?;
    let time_tracking = json!({
        "cards_with_runs": tt.cards_with_runs, "runs": tt.runs, "agent_minutes": tt.agent_minutes,
        "input_tokens": tt.input_tokens, "output_tokens": tt.output_tokens,
        "done_cards": {"count": tt.done_cards.count, "median_minutes": tt.done_cards.median_minutes, "p90_minutes": tt.done_cards.p90_minutes},
    });
    Ok(json!({"project": {
        "id": p.id, "key": p.key, "number": p.number, "name": p.name, "client": p.client_name, "status": p.status, "goal_md": p.goal_md,
        "repo_path": p.repo_path, "default_branch": p.default_branch, "color": p.color,
        "repository": p.repo_url, "provider": super::provider(p.repo_url.as_deref()),
        // GA-86: whether merge_pull_request may merge its pull requests (the user's switch, set in the app)
        "team_lead_may_merge": p.lead_may_merge,
        // GA-212: how many of its cards may be in a test run (on a card in a Testing column) at the same time; null: no
        // limit of its own
        "test_runs_at_once": p.test_runs_at_once,
        // GA-225: the team whose board its cards are on (update_project's team moves it)
        "team": p.team_name,
        // HT-155: its website and what its page said when it was last read (null: never read); never its icon
        "website_url": p.website_url, "site": site_json(p.site.as_ref()),
    }, "tasks_by_column": by_column, "time_tracking": time_tracking, "docs": docs, "files": files}))
}

pub(crate) fn list_tasks(cx: &Cx, a: &Args) -> Result<Value, String> {
    let project = match a.opt("project") { Some(p) => Some(resolve::project(cx, &p)?), None => None };
    let include_done = a.flag("include_done").unwrap_or(false);
    let mut list = if a.flag("archived").unwrap_or(false) {
        tasks::archived(cx.db(), project.as_ref().map(|p| p.id.as_str())).map_err(err)?
    } else {
        tasks::list(cx.db(), &TaskFilter { project_id: project.as_ref().map(|p| p.id.clone()), open_only: !include_done }).map_err(err)?
    };
    if let Some(c) = a.opt("column") {
        // GA-225: without a project the cards are every team's, so the column may be any team's.
        let name = match &project {
            Some(p) => resolve::column(&resolve::team_of(cx, Some(p))?, &c)?.name,
            None => resolve::column_name_in_any(cx, &c)?,
        };
        list.retain(|t| t.state_name.eq_ignore_ascii_case(&name));
    }
    match a.opt("assignee").as_deref() {
        None => {}
        Some(n) if n.eq_ignore_ascii_case("none") => list.retain(|t| t.assignee_id.is_none()),
        Some(n) => {
            let who = resolve::assignee(cx, n)?;
            list.retain(|t| t.assignee_id.as_deref() == Some(&who));
        }
    }
    if let Some(l) = a.opt("label") {
        list.retain(|t| t.labels.iter().any(|x| x.name.eq_ignore_ascii_case(&l)));
    }
    if let Some(q) = a.opt("text") {
        let q = q.to_lowercase();
        list.retain(|t| t.title.to_lowercase().contains(&q) || t.identifier.to_lowercase() == q);
    }
    let limit = a.int("limit")?.unwrap_or(50).clamp(1, 200) as usize;
    let lines = &list[..list.len().min(limit)];
    // GA-332: each line's agent time and tokens over all its runs, from one card_times for the whole list
    let task_ids: Vec<String> = lines.iter().map(|t| t.id.clone()).collect();
    let times = usage::card_times(cx.db(), &task_ids, max_run_ms(cx)).map_err(err)?;
    let now = ids::now_ms();
    let shown: Vec<Value> = lines.iter().map(|t| {
        let mut v = task_line(t);
        let c = times.get(&t.id);
        v["agent_minutes"] = json!(c.map_or(0, |c| usage::agent_minutes(c, now)));
        v["tokens"] = json!(c.map_or(0, |c| c.input_tokens + c.output_tokens));
        v
    }).collect();
    Ok(json!({"count": list.len(), "shown": shown.len(), "tasks": shown}))
}

pub(crate) async fn get_task(cx: &Cx<'_>, a: &Args) -> Result<Value, String> {
    let t = resolve::task(cx, &a.req("task")?)?;
    let all = comments::list(cx.db(), &t.id).map_err(err)?;
    let skip = all.len().saturating_sub(20);
    let comments: Vec<Value> = all.into_iter().skip(skip).map(|c| json!({"author": c.author_name, "at": ymd(c.created_at), "body_md": c.body_md})).collect();
    let (max_run, now) = (max_run_ms(cx), ids::now_ms());
    let runs: Vec<Value> = runs::list_for_task(cx.db(), &t.id).map_err(err)?.into_iter().take(5).map(|r| {
        // GA-332: what this run took, by the Time tracking tab's rules for one run (null: it never started)
        let (minutes, tokens) = (usage::run_ms(&r, max_run, now).map(usage::whole_minutes), r.input_tokens + r.output_tokens);
        json!({
            "agent": r.agent_name, "status": r.status, "outcome": r.outcome, "trigger": r.trigger, "at": ymd(r.created_at), "summary": r.summary_md, "error": r.error,
            "refused": r.refused, "minutes": minutes, "tokens": tokens,
        })
    }).collect();
    let files = file_lines(cx, files::list(cx.db(), "task", &t.id).map_err(err)?).await;
    Ok(json!({"task": task_fields(cx, &t, max_run, now)?, "comments": comments, "runs": runs, "files": files}))
}

/// get_task's `task`: the card's own fields, what it builds on and what builds on it, and its agents' time at `now` (runs
/// cut off at `max_run`).
fn task_fields(cx: &Cx, t: &Task, max_run: i64, now: i64) -> Result<Value, String> {
    // GA-332: over all its runs, not only the 5 get_task lists
    let time = usage::card_times(cx.db(), std::slice::from_ref(&t.id), max_run).map_err(err)?.remove(&t.id);
    // GA-228: the cards it builds on (merged: in Deploy or Done, so their code is on main) and those that build on it.
    let links = gizai_core::builds_on::of(cx.db(), &t.id).map_err(err)?;
    let builds_on: Vec<Value> = links.builds_on.iter().map(|l| {
        let mut v = json!({"task": l.identifier, "title": l.title, "column": l.column, "merged": l.merged});
        if let Some(h) = &l.hold {
            v["hold"] = json!(h);
        }
        v
    }).collect();
    let needed_by: Vec<Value> = links.needed_by.iter().map(|l| json!({"task": l.identifier, "title": l.title, "column": l.column})).collect();
    let mut out = json!({
        "id": t.id, "task": t.identifier, "title": t.title, "project": t.project_name, "column": t.state_name, "priority": t.priority,
        "assignee": t.assignee_name, "labels": t.labels.iter().map(|l| l.name.clone()).collect::<Vec<_>>(), "hold": t.hold,
        "hold_reason": t.hold_reason, "testing": t.testing, "description_md": t.description_md, "acceptance_md": t.acceptance_md, "branch": t.branch,
        // GA-70: its question is with you (the Chief's run on it answers or asks the user).
        "with_team_lead": t.with_lead,
        // GA-111: pinned to a person who does it by hand (Open in editor): no agent takes it until they hand it over.
        "by_hand": t.by_hand,
        // GA-261: on hold for the user's OK after a tool from outside Hersir (GA-101): only the user takes that hold off.
        "waiting_for_ok": t.waits_for_your_ok(),
        "created": ymd(t.created_at), "updated": ymd(t.updated_at),
        "archived": t.archived_at.is_some(), "archived_on": t.archived_at.map(ymd), "archived_by": t.archived_by,
        "builds_on": builds_on, "needed_by": needed_by,
        "agent_time": agent_time(time.as_ref(), now),
    });
    // HT-111: only for a card in a batch: the batch, what the card is to it (card, or qa: its QA card), and for a card whether
    // Hersir merged it into the batch's feature branch
    if let Some((b, role)) = gizai_core::batches::of_task(cx.db(), &t.id).map_err(err)? {
        let mut v = json!({"name": b.name, "branch": b.branch, "role": role, "cards": b.identifiers(), "qa_task": b.qa_task,
                           "merged_into_main": b.merged_at.is_some()});
        if let Some(c) = b.cards.iter().find(|c| c.id == t.id) {
            v["merged_into_branch"] = json!(c.merged);
        }
        out["batch"] = v;
    }
    Ok(out)
}

fn agent_json(cx: &Cx, m: &team::Member, live: &[crate::runs::LiveRun]) -> Value {
    let spent = runs::agent_spend_since(cx.db(), &m.actor_id, runs::month_start_ms(ids::now_ms())).unwrap_or(0);
    // HT-22: on Default, the model and effort of its default line (Settings → Defaults; a card's project may have its own)
    let line = gizai_core::runs_on::agent_line(cx.db(), m, None).ok();
    let (model, effort) = match line.as_ref().filter(|_| m.runs_on_default) {
        Some(l) => (l.model.clone(), l.effort.clone()),
        None => (m.model.clone(), m.effort.clone()),
    };
    let mut v = json!({
        "id": m.actor_id, "name": m.name, "role": m.role_key, "title": m.title, "status": m.status,
        "columns": gizai_core::columns::of_agent(cx.db(), &m.actor_id).unwrap_or_default(), "model": model, "effort": effort, "cards_at_once": m.max_runs,
        "runs_on_default": m.runs_on_default,
        "working": live.iter().any(|r| r.agent_id == m.actor_id),
        "spent_this_month_usd": usd(spent),
        // HT-47: why its board checks are paused (3 failures in a row), for every agent that has one
        "board_check_paused": m.board_check_paused,
    });
    // HT-49: no monthly budget, Chat, folders, Use memory or shared memory folder any more. The Chief's heartbeat stays
    // (HT-72): its board_check_minutes, on the Chief only.
    if m.chat_enabled {
        v["board_check_minutes"] = json!(m.board_check_minutes);
    }
    // HT-44: a Coordinator, with the project it coordinates (its key)
    if let Some(p) = m.coordinator_of.as_deref() {
        v["coordinates"] = json!(gizai_core::projects::get(cx.db(), p).map(|p| p.key).unwrap_or_else(|_| p.to_string()));
    }
    v
}

/// The agents, of one team when `team` is given (GA-225); with more than one team each says its team.
pub(crate) fn list_agents(cx: &Cx, a: &Args) -> Result<Value, String> {
    let only = match a.opt("team") { Some(r) => Some(resolve::team(cx, &r)?.id), None => None };
    let teams = team::list(cx.db()).map_err(err)?;
    let live = crate::runs::live(cx.st);
    let agents: Vec<Value> = team::all_agents(cx.db()).map_err(err)?.iter()
        .filter(|(t, _)| only.as_ref().is_none_or(|o| o == t))
        .map(|(t, m)| {
            let mut v = agent_json(cx, m, &live);
            if teams.len() > 1 {
                v["team"] = json!(teams.iter().find(|x| &x.id == t).map(|x| x.name.clone()));
            }
            v
        })
        .collect();
    Ok(json!({"count": agents.len(), "agents": agents}))
}

pub(crate) fn get_agent(cx: &Cx, a: &Args) -> Result<Value, String> {
    let m = resolve::agent(cx, &a.req("agent")?)?;
    let live = crate::runs::live(cx.st);
    let mut v = agent_json(cx, &m, &live);
    // HT-21: no permission mode and no allowed commands: Hersir has no tool rules of its own. Its web tools and built-in
    // tools as saved, to show: they can't be switched from chat. HT-20: Hersir keeps no MCP servers (an agent has your CLI's
    // own), and no run gets its browser (HT-19), so neither is here.
    let c = gizai_core::cli_tools::agent_cli_tools(cx.db(), &m.actor_id).map_err(err)?;
    v["web_search"] = json!(c.web_search);
    v["web_fetch"] = json!(c.web_fetch);
    v["fetch_domains"] = json!(c.fetch_domains);
    v["builtin_tools_on"] = json!(c.builtin);
    v["slash_commands"] = json!(c.slash_commands);
    // Memory: the folder its notes are in. HT-90: Memory is the Chief's, so only the Chief has one, Chief/; another agent has none
    // (null), and what it kept before is in Chief/Archive/Agents/. HT-49: no Use memory and no Shares memory with any more.
    v["memory_folder"] = if m.is_lead || m.chat_enabled { json!(format!("{}/", gizai_core::memory::LEAD)) } else { Value::Null };
    v["instructions_md"] = json!(m.instructions_md);
    let recent: Vec<Value> = runs::list_for_agent(cx.db(), &m.actor_id, 10).map_err(err)?.into_iter().map(|r| json!({
        "status": r.status, "outcome": r.outcome, "trigger": r.trigger, "at": ymd(r.created_at), "cost_usd": usd(r.cost_usd_micros), "error": r.error,
        "task": r.task_id.as_deref().and_then(|t| tasks::get(cx.db(), t).ok()).map(|t| t.identifier), "refused": r.refused,
    })).collect();
    Ok(json!({"agent": v, "recent_runs": recent}))
}

pub(crate) fn list_docs(cx: &Cx, a: &Args) -> Result<Value, String> {
    let p = resolve::project(cx, &a.req("project")?)?;
    let list: Vec<Value> = docs::list(cx.db(), &p.id).map_err(err)?.into_iter()
        .map(|d| json!({"id": d.id, "title": d.title, "version": d.current_version, "updated": ymd(d.updated_at)})).collect();
    Ok(json!({"project": p.key, "docs": list}))
}

pub(crate) fn read_doc(cx: &Cx, a: &Args) -> Result<Value, String> {
    let project = match a.opt("project") { Some(p) => Some(resolve::project(cx, &p)?), None => None };
    let d = resolve::doc(cx, &a.req("doc")?, project.as_ref())?;
    let key = d.project_id.as_ref().and_then(|id| projects::get(cx.db(), id).ok()).map(|p| p.key);
    Ok(json!({"doc": {"id": d.id, "title": d.title, "project": key, "version": d.current_version, "updated": ymd(d.updated_at), "body_md": d.body_md}}))
}

pub(crate) fn list_people(cx: &Cx) -> Result<Value, String> {
    let people: Vec<Value> = users::list(cx.db()).map_err(err)?.into_iter().map(|p| json!({
        "id": p.id, "name": p.name, "email": p.email, "title": p.title, "open_tasks": p.open_tasks, "you": p.id == cx.st.you_id,
    })).collect();
    Ok(json!({"people": people}))
}

/// What a column does, in one line: "Auto: Backend Agent and Frontend Agent take cards by priority and move them to In
/// progress", "Manual: press Run on a card", "You review and merge; merged cards go to Deploy".
pub(crate) fn column_line(s: &team::WorkflowState, t: &team::Team) -> String {
    let next = s.next_state_id.as_ref().and_then(|n| t.states.iter().find(|x| &x.id == n)).map(|x| x.name.clone());
    let names: Vec<String> = s.agent_ids.iter().map(|id| t.members.iter().find(|m| &m.actor_id == id).map(|m| m.name.clone()).unwrap_or_else(|| "(removed agent)".into())).collect();
    let who = match names.len() {
        0 => String::new(),
        1 => names[0].clone(),
        n => format!("{} and {}", names[..n - 1].join(", "), names[n - 1]),
    };
    match s.category.as_str() {
        "backlog" => "New cards wait here; nothing starts by itself".into(),
        "review" => match next {
            Some(n) => format!("You review and merge; merged cards go to {n}"),
            None => "You review and merge; merged cards go to the first Deploy column, else Done".into(),
        },
        "done" | "cancelled" => "Finished cards; nothing starts here".into(),
        _ if s.auto && names.is_empty() => "Auto, but no agent is on it: put one on it, or its cards wait".into(),
        _ if s.auto => {
            let verb = if names.len() == 1 { "takes" } else { "take" };
            match next {
                Some(n) if s.category == "ready" => format!("Auto: {who} {verb} cards by priority and move them to {n}"),
                Some(n) => format!("Auto: {who} {verb} cards by priority; done, they go to {n}"),
                None => format!("Auto: {who} {verb} cards by priority"),
            }
        }
        _ => {
            let run = if who.is_empty() { "press Run on a card and pick an agent".to_string() } else { format!("press Run on a card to start {}", names[0]) };
            match next {
                Some(n) => format!("Manual: {run}; done, it goes to {n}"),
                None => format!("Manual: {run}"),
            }
        }
    }
}

/// The board's columns: of the `team` given (a name or an id), else of the only team, else every team's under its name
/// (GA-225); and the labels, which all teams share.
pub(crate) fn workflow(cx: &Cx, a: &Args) -> Result<Value, String> {
    let teams: Vec<team::Team> = match a.opt("team") {
        Some(r) => vec![resolve::team(cx, &r)?],
        None => team::list(cx.db()).map_err(err)?.iter().map(|t| team::get(cx.db(), &t.id).map_err(err)).collect::<Result<_, _>>()?,
    };
    // Every team has all the labels.
    let labels: Vec<String> = teams.first().map(|t| t.labels.iter().map(|l| l.name.clone()).collect()).unwrap_or_default();
    match teams.as_slice() {
        [] => Err("there is no team".into()),
        [t] => Ok(json!({"team": t.name, "columns": columns_json(t), "labels": labels})),
        all => Ok(json!({
            "teams": all.iter().map(|t| json!({"team": t.name, "columns": columns_json(t)})).collect::<Vec<_>>(),
            "labels": labels,
        })),
    }
}

/// A column's kind, as get_workflow names it and add_column takes it (waiting, work, testing, review, deploy, done,
/// backlog), from its category; a category with no kind (cancelled) as it is.
pub(crate) fn kind_of(category: &str) -> String {
    gizai_core::columns::KINDS.iter().find(|(_, cat)| *cat == category).map(|(k, _)| *k).unwrap_or(category).to_string()
}

/// A team's columns in board order, as get_workflow lists them.
fn columns_json(t: &team::Team) -> Vec<Value> {
    let kind = kind_of;
    t.states.iter().map(|s| {
        let agents: Vec<String> = s.agent_ids.iter().filter_map(|id| t.members.iter().find(|m| &m.actor_id == id).map(|m| m.name.clone())).collect();
        let next = s.next_state_id.as_ref().and_then(|n| t.states.iter().find(|x| &x.id == n)).map(|x| x.name.clone());
        json!({"name": s.name, "kind": kind(&s.category), "agents": agents,
               "start": if gizai_core::columns::takes_agents(&s.category) { if s.auto { "auto" } else { "manual" } } else { "none" },
               "next": next, "what_happens": column_line(s, t)})
    }).collect()
}
