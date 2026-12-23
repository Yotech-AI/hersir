//! Hersir Cloud Teams on this computer (HT-136; research 3.1, 3.6, 5.1 to 5.3, phase 2): the account's workspaces,
//! opening one here, sharing a project from the computer it lives on, and sending its changes.
//!
//! - **Workspaces** (`list`): the account's, from Hersir Cloud, each with your role and whether it is open here
//!   (`cloud_workspaces`). `open` and `close` tell Hersir Cloud (`POST`/`DELETE /workspaces/{ws}/devices`); a workspace
//!   this computer shares a project with doesn't close until the project stops being shared.
//! - **Sharing** (`share`): the project is marked shared and its rows go up in one call (`POST /workspaces/{ws}/projects`),
//!   rows whose text looks secret held back in the outbox; from then on the capture triggers put every change of its rows
//!   in the outbox (`gizai_core::cloud_share`). Only this computer writes (phase 2). `unshare` stops it on Hersir Cloud
//!   and here; what still waited for it goes.
//! - **The sender** (`start`, `send_now`): the outbox goes to Hersir Cloud in order, one workspace at a time, in pages of
//!   500, on the ring (the doorbell's `ws.changed` on `private-workspace.<ws>`, and each time it joins that channel again),
//!   soon after a write that captured something, and every 30 seconds without either (`EVERY`), also after a failure.
//!   Before a change goes, the secret check reads its text: one that looks secret is refused here with 3.6's sentence and
//!   never sent. A change Hersir Cloud refuses stays in the outbox with its reason (`outbox_items`, Try again, Drop). On the
//!   ring, the workspace's feed is read after its last seq (`pull`): in phase 2 nothing comes back to apply but this
//!   computer's own changes, with their numbers.
//! - **Events**: `workspaces-changed` (the list, shares, roles; no payload: ask `workspaces` again) and `outbox-changed`
//!   (with the outbox's items); the rows of shared projects keep using `rows-changed`.
//!
//! HT-139 (phase 3, the contract with HC-d; `gizai_core::cloud_copy`):
//!
//! - **Open on this computer** (`open_shared`): a member opens a workspace's shared project here with their folder and
//!   their agents on its columns: its rows (`GET …/projects/{id}/rows`), then the feed after that point; refused while a
//!   project here has its key (risk 7).
//! - **Applying**: the feed (`pull`) is written here with capture off, on both a copy and the computer that shared it;
//!   `410 too_old` loads each shared project's rows again. HT-186: a project that stopped being shared (the feed's
//!   `shared_projects`, or `404 not_found` for its rows) goes from a copy, and on the computer it lives on it is no longer
//!   shared (`stopped`); one shared again is loaded again.
//! - **A plan that ended** (HT-186): `402 plan_required` keeps the workspace's changes waiting, as they are, until its owner
//!   renews it; the other workspaces' go.
//! - **Members** (`members_of`, `sync_members`): each member is a person actor with `id = member_id`, read when a
//!   workspace opens, at `members.changed`, at each reconnect and daily; `is_you` marks yours.
//! - **Writes**: a copy's writes go through the outbox like the sharing computer's; a change going up names your member
//!   actor where it named you; the answer gives a new card its number and a row its version; a refused change goes back
//!   to the server's row and stays in the outbox with its line.
//! - **A removal** (`removed`): at `member.removed`, a `403 not_member` from any call, or a workspace no longer listed,
//!   its copies, members and outbox go from this computer.
//! - **Daily** (`daily`): each shared project against the server's rows (`check_copy`; when they differ, it is loaded
//!   again from the server's), each workspace's members, and the audit log's signed heads for owners and admins.
//!
//! HT-140 (phase 3, Take and claims; `crate::claims`): `take_card`, `release_card` and `card_claim`; the sender renews the
//! claims of live runs every 5 minutes, at once after a reconnect and after a `claim.changed` for a card this computer
//! holds (`claims_due`), and takes a card you assigned to yourself here once Hersir Cloud took that change.
//!
//! HT-170: the sender reads each open workspace's claims (`claims::read_due`: `GET /workspaces/{ws}/claims`) at its start,
//! after a reconnect and every 5 minutes, a workspace's once its channel joined again, and at once after a `claim.changed`
//! (`claims_read_due`), after the feed; opening a shared project here reads them too. So another computer's Take shows here.
//!
//! Usable without a Tauri app (tests): everything here blocks, the commands run it off the main thread, and a test
//! points it at the fake Hersir Cloud through `cloud::Cloud::set_config` as Cloud Backup's tests do.
use std::collections::{BTreeMap, HashMap};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use gizai_cloud_client::Error as CloudError;
use gizai_cloud_client::workspaces::{self as api, ChangeOut, ChangesIn, NewSharedProject, PAGE};
use gizai_core::cloud_copy::{self, Drift, Incoming, Member, MemberIn, OpenCopy, RollBack};
use gizai_core::cloud_share::{self, OpenWorkspace, OutboxItem, Refusal, SharedProject};
use gizai_core::{ids, sharing};
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::claims::CardClaim;
use crate::runs::Note;

/// How often the outbox goes without the ring, and how long it waits after a send that failed.
pub const EVERY: Duration = Duration::from_secs(30);
/// How often the sender looks whether a write captured something.
const TICK: Duration = Duration::from_secs(1);

/// The refusals, word for word.
pub const NOT_SHARED: &str = "This project isn't shared with a workspace.";
pub const NOT_A_MEMBER: &str = "You aren't a member of that workspace.";
pub const NOT_HERE: &str = "This project was shared from another computer: stop sharing it there.";
/// HT-139.
pub const NOT_IN_WORKSPACE: &str = "This project isn't shared with that workspace.";
pub const PICK_FOLDER: &str = "Pick the folder with your clone of its repository.";

/// How often the sender looks whether a daily job is due (`daily`).
const DAILY_LOOK: Duration = Duration::from_secs(60 * 60);
/// The tables a shared project's rows are in, as `rows-changed` names them.
const SHARED_TABLES: &[&str] = &[
    "projects", "clients", "repos", "workflow_states", "tasks", "comments", "labels", "task_labels", "task_builds_on", "batches",
    "batch_cards", "run_summaries", "actors",
];

/// A workspace of the account, as Settings → Hersir Cloud → Workspaces shows it (`Workspace`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub id: String,
    pub name: String,
    /// `owner`, `admin`, `member` or `viewer`.
    pub role: String,
    pub member_id: String,
    pub open_here: bool,
}

/// HT-142: a project a workspace shares, as **Open on this computer** shows it: its name, key and colour, its repository,
/// its columns (to put your agents on), whether it is on this computer already (`here`: shared from here or opened here),
/// and risk 7's sentence when a project of this computer has its key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceProject {
    pub workspace_id: String,
    pub project_id: String,
    pub key: String,
    pub name: String,
    pub color: Option<String>,
    pub repo_url: Option<String>,
    pub default_branch: Option<String>,
    pub columns: Vec<WorkspaceColumn>,
    pub here: bool,
    pub key_taken: Option<String>,
}

/// A column of a shared project (`workflow_states`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceColumn {
    pub id: String,
    pub name: String,
    pub category: String,
    /// HT-171: the column its finished cards go to; a column without one can't start cards by itself.
    pub next_state_id: Option<String>,
}

/// The sender in memory: its thread, whether it was rung, and one send at a time.
#[derive(Default)]
pub struct Teams {
    wake: Mutex<Wake>,
    woken: Condvar,
    thread: Mutex<Option<JoinHandle<()>>>,
    /// Held while the outbox is sent, so two sends never overlap (the thread's and a command's).
    sending: Mutex<()>,
}

#[derive(Default)]
struct Wake {
    /// The workspaces that rang since the sender last looked (None: all of them, a reconnect).
    rang: Vec<Option<String>>,
    /// HT-139: the workspaces whose members changed (`members.changed`).
    members: Vec<String>,
    /// HT-140: the cards this computer holds a claim of whose claim changed (`claim.changed`): checked at once.
    claims: Vec<String>,
    /// HT-170: the workspaces whose claims are read at once: the card a `claim.changed` named, or None for all of them (its
    /// channel joined again).
    claim_reads: Vec<(String, Option<String>)>,
    stop: bool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

fn teams(st: &AppState) -> &Teams {
    &st.cloud.teams
}

fn core(e: gizai_core::Error) -> String {
    match e {
        gizai_core::Error::Invalid(m) => m,
        e => e.to_string(),
    }
}

fn sharing_version() -> u32 {
    sharing::SharingSchema::load().map(|s| s.version).unwrap_or(1)
}

/// The sentence for a refusal of a workspace's call. HT-186: a workspace whose plan ended, or without a free seat, says so
/// itself (`402 plan_required`: "Yotech is read-only because its plan has ended. Its owner can renew it."); the rest reads
/// as any call's (`cloud::refused`).
pub(crate) fn refused(st: &AppState, e: CloudError) -> String {
    match e {
        CloudError::PlanRequired(m) if !m.is_empty() => m,
        e => crate::cloud::refused(st, e),
    }
}

/// `workspaces-changed`.
pub fn workspaces_changed(st: &AppState) {
    (st.notify)(Note::WorkspacesChanged);
}

/// `outbox-changed`, with the outbox's items.
pub fn outbox_changed(st: &AppState) {
    (st.notify)(Note::OutboxChanged(outbox_items(st).unwrap_or_default()));
}

/// `rows-changed` for each of these tables of shared projects.
fn rows_changed<'a>(st: &AppState, tables: impl IntoIterator<Item = &'a str>) {
    let mut told: Vec<&'static str> = Vec::new();
    for t in tables {
        if let Some(name) = SHARED_TABLES.iter().find(|n| **n == t)
            && !told.contains(name)
        {
            told.push(name);
            (st.notify)(Note::RowsChanged(name));
        }
    }
}

// ---- workspaces ----

/// The account's workspaces (`GET /workspaces`), each with whether it is open here; the open ones' names and roles are
/// kept up to date here. "Sign in to Hersir Cloud first." while signed out.
pub fn list(st: &AppState) -> Result<Vec<Workspace>, String> {
    let signed = crate::cloud::signed(st)?;
    let list = signed.api.workspaces().map_err(|e| refused(st, e))?;
    let open = cloud_share::open_workspaces(&st.db).map_err(core)?;
    // HT-139: a workspace open here that the account is no longer in: you were removed
    for o in open.iter().filter(|o| !list.iter().any(|w| w.id == o.id)) {
        removed(st, &o.id);
    }
    let open = cloud_share::open_workspaces(&st.db).map_err(core)?;
    let mut moved = false;
    let out = list.into_iter().map(|w| {
        let open_here = open.iter().any(|o| o.id == w.id);
        if open_here {
            moved |= cloud_share::update_workspace(&st.db, &w.id, &w.name, &w.role, &w.member_id).unwrap_or(false);
        }
        Workspace { id: w.id, name: w.name, role: w.role, member_id: w.member_id, open_here }
    }).collect();
    if moved {
        workspaces_changed(st);
    }
    Ok(out)
}

/// Opens the workspace on this computer: Hersir Cloud hears it (`POST /workspaces/{ws}/devices`), the doorbell joins its
/// channel, and its changes are followed from now on.
pub fn open(st: &AppState, workspace_id: &str) -> Result<(), String> {
    let signed = crate::cloud::signed(st)?;
    let list = signed.api.workspaces().map_err(|e| refused(st, e))?;
    let Some(w) = list.into_iter().find(|w| w.id == workspace_id) else { return Err(NOT_A_MEMBER.into()) };
    signed.api.open_workspace(&w.id, st.db.device_id()).map_err(|e| refused(st, e))?;
    let had = cloud_share::open_workspaces(&st.db).map_err(core)?.into_iter().find(|o| o.id == w.id);
    cloud_share::open_workspace(&st.db, &OpenWorkspace {
        id: w.id.clone(),
        name: w.name,
        role: w.role,
        member_id: w.member_id,
        opened_at: had.as_ref().map(|h| h.opened_at).unwrap_or_else(ids::now_ms),
        last_seq: had.map(|h| h.last_seq).unwrap_or(0),
        sharing_version: sharing_version() as i64,
    }).map_err(core)?;
    crate::remote::doorbell::workspace(st, &w.id, true);
    // HT-139: its members, as actors
    if let Err(e) = sync_members(st, &w.id) {
        eprintln!("hersir: reading a workspace's members failed: {e}");
    }
    workspaces_changed(st);
    rang(st, Some(&w.id));
    Ok(())
}

/// Closes the workspace on this computer. Refused while this computer shares a project with it: stop sharing first. A
/// workspace Hersir Cloud no longer has you in closes here all the same.
pub fn close(st: &AppState, workspace_id: &str) -> Result<(), String> {
    let hosted = cloud_share::shared_projects(&st.db).map_err(core)?.into_iter()
        .any(|p| p.workspace_id == workspace_id && p.mode == "host");
    if hosted {
        // the core's sentence, with the project's key
        return cloud_share::close_workspace(&st.db, workspace_id).map_err(core);
    }
    let signed = crate::cloud::signed(st)?;
    match signed.api.close_workspace(workspace_id, st.db.device_id()) {
        Ok(()) => {}
        Err(e) if api::is(&e, "not_member") || api::is(&e, "not_found") => {}
        Err(e) => return Err(refused(st, e)),
    }
    cloud_share::close_workspace(&st.db, workspace_id).map_err(core)?;
    crate::remote::doorbell::workspace(st, workspace_id, false);
    workspaces_changed(st);
    outbox_changed(st);
    rows_changed(st, SHARED_TABLES.iter().copied());
    Ok(())
}

/// You were removed from a workspace (`member.removed`; HT-139: or any call answered `403 not_member`, or it is no longer
/// listed): it goes from this computer with its copies, its members and its outbox ("You were removed from Yotech. Its
/// projects are gone from this computer; your branches and worktrees stay."), and the projects this computer shared with
/// it stay here, no longer shared.
pub fn removed(st: &AppState, workspace_id: &str) {
    let name = cloud_share::open_workspaces(&st.db).ok().and_then(|l| l.into_iter().find(|w| w.id == workspace_id)).map(|w| w.name);
    match cloud_share::forget_workspace(&st.db, workspace_id) {
        Ok(keys) if !keys.is_empty() => eprintln!("hersir: you were removed from {}: {} went from this computer; branches and worktrees stay",
                                                   name.as_deref().unwrap_or("a workspace"), keys.join(", ")),
        Ok(_) => {}
        Err(e) => eprintln!("hersir: forgetting a workspace you were removed from failed: {e}"),
    }
    crate::remote::doorbell::workspace(st, workspace_id, false);
    // HT-171: the window tells you, once (TC06)
    if let Some(name) = name {
        (st.notify)(Note::WorkspaceRemoved(name));
    }
    workspaces_changed(st);
    outbox_changed(st);
    rows_changed(st, SHARED_TABLES.iter().copied());
}

// ---- a shared project on this computer (HT-139) ----

/// Opens the workspace's shared project here (**Open on this computer**): the workspace opens here first if it isn't,
/// its members are read, the project's rows come down and are written here as a copy with `folder` (your clone of its
/// repository) and your agents on its columns (`columns`: column id → agent ids), then the changes after them. Refused
/// while a project here has its key ("You already have a project HT on this computer. Rename it to open the workspace's
/// HT here.").
pub fn open_shared(st: &AppState, workspace_id: &str, project_id: &str, folder: &str, columns: BTreeMap<String, Vec<String>>) -> Result<(), String> {
    open_shared_auto(st, workspace_id, project_id, folder, columns, Vec::new())
}

/// HT-171: **Open on this computer** with the columns that start its cards by themselves here (`auto`, column ids: Starts
/// cards by itself), as `open_shared`.
pub fn open_shared_auto(st: &AppState, workspace_id: &str, project_id: &str, folder: &str, columns: BTreeMap<String, Vec<String>>,
                        auto: Vec<String>) -> Result<(), String> {
    let folder = folder.trim();
    if folder.is_empty() || !std::path::Path::new(folder).is_dir() {
        return Err(PICK_FOLDER.into());
    }
    if !cloud_share::open_workspaces(&st.db).map_err(core)?.iter().any(|w| w.id == workspace_id) {
        open(st, workspace_id)?;
    } else if let Err(e) = sync_members(st, workspace_id) {
        eprintln!("hersir: reading a workspace's members failed: {e}");
    }
    let signed = crate::cloud::signed(st)?;
    let rows = match signed.api.project_rows(workspace_id, project_id) {
        Ok(r) => r,
        Err(e) if api::is(&e, "not_found") => return Err(NOT_IN_WORKSPACE.into()),
        Err(e) if api::is(&e, "not_member") => {
            removed(st, workspace_id);
            return Err(NOT_A_MEMBER.into());
        }
        Err(e) => return Err(refused(st, e)),
    };
    let alone = !cloud_share::shared_projects(&st.db).map_err(core)?.iter().any(|p| p.workspace_id == workspace_id);
    cloud_copy::open_copy(&st.db, workspace_id, project_id, &rows.rows, rows.seq, &OpenCopy { folder: folder.to_string(), columns, auto })
        .map_err(core)?;
    // the first project of the workspace here: its feed is read from the rows on; else the others' place stays
    if alone {
        cloud_share::set_last_seq(&st.db, workspace_id, rows.seq).map_err(core)?;
    }
    let _ = cloud_copy::set_checked(&st.db, project_id, ids::now_ms());
    workspaces_changed(st);
    rows_changed(st, SHARED_TABLES.iter().copied());
    if let Err(e) = pull(st, workspace_id) {
        eprintln!("hersir: reading a workspace's changes failed: {e}");
    }
    // HT-170: the cards another computer took show at once
    if let Err(e) = crate::claims::read(st, workspace_id, None) {
        eprintln!("hersir: reading a workspace's claims failed: {e}");
    }
    Ok(())
}

/// HT-142: the projects the workspace shares (`GET /workspaces/{ws}/projects`), each with what Open on this computer
/// shows, from its rows (`GET …/projects/{id}/rows`); a project that stopped being shared meanwhile is left out. One that is
/// on this computer already (`here`) comes with its id and key only: its rows aren't read.
pub fn projects_of(st: &AppState, workspace_id: &str) -> Result<Vec<WorkspaceProject>, String> {
    let signed = crate::cloud::signed(st)?;
    let listed = match signed.api.listed_projects(workspace_id) {
        Ok(l) => l,
        Err(e) if api::is(&e, "not_member") => {
            removed(st, workspace_id);
            return Err(NOT_A_MEMBER.into());
        }
        Err(e) => return Err(refused(st, e)),
    };
    let here = cloud_share::shared_projects(&st.db).map_err(core)?;
    let text = |v: &serde_json::Value, k: &str| v.get(k).and_then(serde_json::Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
    let live = |v: &serde_json::Value| v.get("deleted_at").is_none_or(serde_json::Value::is_null);
    let mut out = Vec::new();
    for p in listed {
        // one on this computer already: its rows aren't read again (only the ones to open are)
        if here.iter().any(|h| h.project_id == p.project_id) {
            out.push(WorkspaceProject {
                workspace_id: workspace_id.to_string(), name: p.key.clone(), color: None, repo_url: None, default_branch: None, columns: Vec::new(),
                here: true, key_taken: None, key: p.key, project_id: p.project_id,
            });
            continue;
        }
        let rows = match signed.api.project_rows(workspace_id, &p.project_id) {
            Ok(r) => r.rows,
            Err(e) if api::is(&e, "not_found") => continue,
            Err(e) => return Err(refused(st, e)),
        };
        let empty = Vec::new();
        let list = |t: &str| rows.get(t).unwrap_or(&empty);
        let Some(project) = list("projects").iter().find(|r| text(r, "id").as_deref() == Some(p.project_id.as_str())) else { continue };
        let key = text(project, "key").unwrap_or_else(|| p.key.clone());
        let team = text(project, "team_id");
        let repo = list("repos").iter().find(|r| text(r, "project_id").as_deref() == Some(p.project_id.as_str()) && live(r));
        let mut states: Vec<&serde_json::Value> = list("workflow_states").iter()
            .filter(|s| live(s) && (team.is_none() || text(s, "team_id") == team)).collect();
        states.sort_by_key(|s| text(s, "sort_key").unwrap_or_default());
        out.push(WorkspaceProject {
            workspace_id: workspace_id.to_string(),
            name: text(project, "name").unwrap_or_else(|| key.clone()),
            color: text(project, "color"),
            repo_url: repo.and_then(|r| text(r, "remote_url")),
            default_branch: repo.and_then(|r| text(r, "default_branch")),
            columns: states.into_iter().map(|s| WorkspaceColumn {
                id: text(s, "id").unwrap_or_default(),
                name: text(s, "name").unwrap_or_default(),
                category: text(s, "category").unwrap_or_default(),
                next_state_id: text(s, "next_state_id"),
            }).collect(),
            here: here.iter().any(|h| h.project_id == p.project_id),
            key_taken: cloud_copy::key_taken(&st.db, &key, &p.project_id).map_err(core)?,
            key,
            project_id: p.project_id,
        });
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(out)
}

/// Reads the workspace's members from Hersir Cloud and keeps them here as actors (`cloud_copy::set_members`). True when
/// anything changed. A removal (`403 not_member`) wipes the workspace here.
pub fn sync_members(st: &AppState, workspace_id: &str) -> Result<bool, String> {
    let signed = crate::cloud::signed(st)?;
    match signed.api.members(workspace_id) {
        Ok(list) => {
            let list: Vec<MemberIn> = list.into_iter()
                .map(|m| MemberIn { member_id: m.member_id, name: m.name, email: m.email, role: m.role }).collect();
            let changed = cloud_copy::set_members(&st.db, workspace_id, &list).map_err(core)?;
            if changed {
                workspaces_changed(st);
                rows_changed(st, ["actors"]);
            }
            Ok(changed)
        }
        Err(e) if api::is(&e, "not_member") => {
            removed(st, workspace_id);
            Ok(true)
        }
        Err(e) => Err(refused(st, e)),
    }
}

/// The workspace's members, each with their actor id here and whether they are you. Open here: read again from Hersir
/// Cloud when it can be reached, else as they are here. Not open here: Hersir Cloud's list, as it is.
pub fn members_of(st: &AppState, workspace_id: &str) -> Result<Vec<Member>, String> {
    if cloud_share::open_workspaces(&st.db).map_err(core)?.iter().any(|w| w.id == workspace_id) {
        if let Err(e) = sync_members(st, workspace_id) {
            eprintln!("hersir: reading a workspace's members failed, so they are as they were here: {e}");
        }
        return cloud_copy::members(&st.db, workspace_id).map_err(core);
    }
    let signed = crate::cloud::signed(st)?;
    let list = signed.api.workspaces().map_err(|e| refused(st, e))?;
    let Some(me) = list.into_iter().find(|w| w.id == workspace_id).map(|w| w.member_id) else { return Err(NOT_A_MEMBER.into()) };
    let mut out: Vec<Member> = signed.api.members(workspace_id).map_err(|e| refused(st, e))?.into_iter().map(|m| Member {
        is_you: m.member_id == me, actor_id: m.member_id.clone(), member_id: m.member_id, name: m.name, role: m.role,
    }).collect();
    out.sort_by_key(|m| m.name.to_lowercase());
    Ok(out)
}

/// The daily check of a shared project here (risk 5): its rows against Hersir Cloud's, after the feed was read; when
/// they differ, the project is loaded again from Hersir Cloud's copy. What was found.
pub fn check_copy(st: &AppState, project_id: &str) -> Result<Drift, String> {
    let Some(p) = cloud_share::shared_with(&st.db, project_id).map_err(core)? else { return Err(NOT_SHARED.into()) };
    pull(st, &p.workspace_id)?;
    let signed = crate::cloud::signed(st)?;
    let rows = match signed.api.project_rows(&p.workspace_id, project_id) {
        Ok(r) => r,
        Err(e) if api::is(&e, "not_member") => {
            removed(st, &p.workspace_id);
            return Err(NOT_A_MEMBER.into());
        }
        Err(e) if api::is(&e, "not_found") && !still_listed(&signed.api, &p.workspace_id, project_id) => {
            stopped(st, project_id);
            return Err(NOT_SHARED.into());
        }
        Err(e) => return Err(refused(st, e)),
    };
    let drift = cloud_copy::check(&st.db, &p.workspace_id, project_id, &rows.rows).map_err(core)?;
    if drift.differs() {
        eprintln!("hersir: a shared project here differs from Hersir Cloud's copy ({} rows here, {} there, {} differ): loading it again",
                  drift.here, drift.server, drift.rows.len());
        load_again(st, &p.workspace_id, project_id, &rows.rows, rows.seq)?;
    }
    cloud_copy::set_checked(&st.db, project_id, ids::now_ms()).map_err(core)?;
    Ok(drift)
}

/// **Load HT again from Yotech**: the shared project becomes Hersir Cloud's copy (`cloud_copy::reload`).
fn load_again(st: &AppState, workspace_id: &str, project_id: &str, rows: &BTreeMap<String, Vec<serde_json::Value>>, seq: i64) -> Result<(), String> {
    cloud_copy::reload(&st.db, workspace_id, project_id, rows, seq).map_err(core)?;
    rows_changed(st, SHARED_TABLES.iter().copied());
    Ok(())
}

/// HT-186: whether the workspace still lists the project. `404 not_found` is also what every call answers while Hersir Cloud
/// has Teams switched off: then there is no list either, and nothing here may go for it.
fn still_listed(cloud: &gizai_cloud_client::Api, workspace_id: &str, project_id: &str) -> bool {
    cloud.listed_projects(workspace_id).map_or(true, |l| l.iter().any(|p| p.project_id == project_id))
}

/// HT-186: Hersir Cloud no longer shares the project: someone else stopped it (its sharer on another computer, an owner or
/// an admin). A copy goes from this computer (`cloud_copy::drop_copy`); on the computer it lives on it stays as it is, no
/// longer shared.
fn stopped(st: &AppState, project_id: &str) {
    let done = match cloud_copy::drop_copy(&st.db, project_id) {
        Ok(Some(key)) => {
            eprintln!("hersir: {key} is no longer shared, so its copy went from this computer; branches and worktrees stay");
            Ok(())
        }
        Ok(None) => cloud_share::unshare(&st.db, project_id),
        Err(e) => Err(e),
    };
    if let Err(e) = done {
        eprintln!("hersir: letting go of a project that is no longer shared failed: {e}");
    }
    workspaces_changed(st);
    outbox_changed(st);
    rows_changed(st, SHARED_TABLES.iter().copied());
}

// ---- sharing ----

/// The projects shared with a workspace, from this computer (`host`) or opened here (`copy`, phase 3).
pub fn shared(st: &AppState) -> Result<Vec<SharedProject>, String> {
    cloud_share::shared_projects(&st.db).map_err(core)
}

/// Shares the project with the workspace, from this computer: the workspace opens here first if it isn't, the project's
/// rows go up (`POST /workspaces/{ws}/projects`), and its changes follow. Rows whose text looks secret stay here, refused
/// in the outbox. A refusal of Hersir Cloud (the key taken there: `409 exists`, a viewer: `403 role`) leaves the project
/// as it was.
pub fn share(st: &AppState, project_id: &str, workspace_id: &str) -> Result<(), String> {
    if !cloud_share::open_workspaces(&st.db).map_err(core)?.iter().any(|w| w.id == workspace_id) {
        open(st, workspace_id)?;
    }
    let signed = crate::cloud::signed(st)?;
    let start = cloud_share::share_begin(&st.db, project_id, workspace_id).map_err(core)?;
    let held = start.held;
    let body = NewSharedProject { project_id: project_id.to_string(), key: start.key, sharing_version: sharing_version(), rows: start.rows };
    match signed.api.share_project(workspace_id, &body) {
        Ok(seq) => {
            let _ = cloud_share::share_done(&st.db, workspace_id, seq);
        }
        Err(e) => {
            if let Err(undo) = cloud_share::share_undo(&st.db, project_id) {
                eprintln!("hersir: taking back a share Hersir Cloud refused failed: {undo}");
            }
            return Err(match e {
                CloudError::Exists(m) => m,
                e => refused(st, e),
            });
        }
    }
    workspaces_changed(st);
    if held > 0 {
        outbox_changed(st);
    }
    rang(st, Some(workspace_id));
    Ok(())
}

/// Stops sharing the project (`DELETE /workspaces/{ws}/projects/{project_id}`): it stays here as it is, and what still
/// waited for it goes. One shared from another computer stops there.
pub fn unshare(st: &AppState, project_id: &str) -> Result<(), String> {
    let Some(p) = cloud_share::shared_with(&st.db, project_id).map_err(core)? else { return Err(NOT_SHARED.into()) };
    if p.mode != "host" {
        return Err(NOT_HERE.into());
    }
    let signed = crate::cloud::signed(st)?;
    match signed.api.unshare_project(&p.workspace_id, project_id) {
        Ok(()) => {}
        Err(e) if api::is(&e, "not_found") || api::is(&e, "not_member") => {}
        Err(e) => return Err(refused(st, e)),
    }
    cloud_share::unshare(&st.db, project_id).map_err(core)?;
    workspaces_changed(st);
    outbox_changed(st);
    Ok(())
}

// ---- the outbox ----

/// What hasn't gone to Hersir Cloud: changes waiting and refused ones, with why.
pub fn outbox_items(st: &AppState) -> Result<Vec<OutboxItem>, String> {
    cloud_share::outbox(&st.db).map_err(core)
}

/// Try again: the refused change waits to be sent again (an added row as it is now), and the sender is rung.
pub fn retry(st: &AppState, id: &str) -> Result<(), String> {
    cloud_share::retry(&st.db, id).map_err(core)?;
    outbox_changed(st);
    rang(st, None);
    Ok(())
}

/// Drop: the change is never sent.
pub fn drop_item(st: &AppState, id: &str) -> Result<(), String> {
    cloud_share::drop_change(&st.db, id).map_err(core)?;
    outbox_changed(st);
    Ok(())
}

/// Sends what waits, in order, workspace by workspace: how many changes Hersir Cloud took or refused. Signed out, or
/// nothing open: nothing goes. Hersir Cloud out of reach, a server error or `426 update_hersir`: the rest waits for the
/// next try and the error comes back. `402 plan_required` (HT-186: the workspace's plan ended) or `404 not_found`: this
/// workspace's changes wait, and the next one's go. A refusal of the whole call (`403 role`, `422`) refuses that page's changes with its
/// message; `403 not_member` is a removal (HT-139).
///
/// HT-139: a change names your member actor where it named you (`cloud_copy::to_members`); what Hersir Cloud took gives
/// a new card its number and the row its version (`took`); a refused change goes back to the server's row and stays in
/// the outbox with its line (`refusal_line`, `roll_back`).
///
/// HT-186: a change of a row Hersir Cloud doesn't have waits with it (`cloud_share::settle_held`), and a card's text says the
/// version it was based on (`cloud_share::set_bases`). After a `version` refusal the feed is read at once.
///
/// HT-169: a card's label goes by the workspace's label id (`cloud_copy::to_shared`); a change of this computer's own
/// label that a shared label is merged with leaves the outbox unsent, and is counted with the rest.
pub fn send_now(st: &AppState) -> Result<usize, String> {
    let _one = lock(&teams(st).sending);
    let waiting = cloud_share::workspaces_waiting(&st.db).map_err(core)?;
    if waiting.is_empty() {
        return Ok(0);
    }
    let Ok(signed) = crate::cloud::signed(st) else { return Ok(0) };
    let version = sharing_version();
    let mut done = 0;
    let mut failure = None;
    let mut tables: Vec<String> = Vec::new();
    // HT-140: the cards' changes Hersir Cloud took, by workspace: a card assigned here to you is taken then
    let mut took_cards: Vec<(String, Vec<(String, String, String, Option<serde_json::Value>)>)> = Vec::new();
    'workspaces: for ws in waiting {
        // the changes whose refusal came without the row: the project's rows are read once, after
        let mut need_rows: BTreeMap<String, Vec<String>> = BTreeMap::new();
        done += cloud_share::settle_held(&st.db, &ws).map_err(core)?;
        loop {
            let page = cloud_share::waiting(&st.db, &ws, PAGE).map_err(core)?;
            if page.is_empty() {
                break;
            }
            // the secret check, before anything leaves
            let mut out = Vec::with_capacity(page.len());
            for ch in page {
                if ch.cols.as_ref().is_some_and(cloud_share::cols_look_secret) {
                    let r = Refusal { error: cloud_share::LOOKS_SECRET.into(), message: cloud_share::secret_sentence(&ch.tbl).into() };
                    cloud_share::refuse(&st.db, &ch.id, &r).map_err(core)?;
                    done += 1;
                } else {
                    out.push(ch);
                }
            }
            if out.is_empty() {
                continue;
            }
            // HT-169: a card's label by the workspace's id; a change of this computer's own label that a shared label
            // is merged with stays here
            let stayed = cloud_copy::to_shared(&st.db, &mut out).map_err(core)?;
            done += stayed;
            if out.is_empty() {
                continue;
            }
            cloud_copy::to_members(&st.db, &mut out).map_err(core)?;
            cloud_share::set_bases(&st.db, &mut out).map_err(core)?;
            let body = ChangesIn {
                device_id: st.db.device_id().to_string(),
                sharing_version: version,
                changes: out.iter().map(|c| ChangeOut {
                    id: c.id.clone(), tbl: c.tbl.clone(), row_id: c.row_id.clone(), op: c.op.clone(), cols: c.cols.clone(),
                    base_version: c.base_version,
                }).collect(),
            };
            match signed.api.send_changes(&ws, &body) {
                Ok(answer) => {
                    let taken: Vec<String> = answer.accepted.iter().map(|a| a.id.clone()).collect();
                    cloud_share::sent(&st.db, &taken, ids::now_ms()).map_err(core)?;
                    let cards: Vec<(String, String, String, Option<serde_json::Value>)> = out.iter()
                        .filter(|c| c.tbl == "tasks" && taken.contains(&c.id))
                        .map(|c| (c.tbl.clone(), c.row_id.clone(), c.op.clone(), c.cols.clone())).collect();
                    if !cards.is_empty() {
                        took_cards.push((ws.clone(), cards));
                    }
                    let numbers: Vec<(String, i64, Option<String>)> =
                        answer.accepted.iter().map(|a| (a.id.clone(), a.version, a.identifier.clone())).collect();
                    if cloud_copy::took(&st.db, &numbers).map_err(core)? > 0 {
                        tables.push("tasks".into());
                    }
                    for r in &answer.refused {
                        let line = cloud_copy::refusal_line(&r.error, &r.message);
                        cloud_share::refuse(&st.db, &r.id, &Refusal { error: r.error.clone(), message: line }).map_err(core)?;
                        roll_back(st, &r.id, &r.error, r.row.as_ref(), &mut need_rows, &mut tables);
                    }
                    if answer.refused.iter().any(|r| r.error == "version") {
                        rang(st, Some(&ws));
                    }
                    let answered = taken.len() + answer.refused.len();
                    done += answered;
                    // HT-139: the place in the feed stays: other members' changes before these come with the next read
                    // an answer that names none of them: the rest waits for the next try, never a loop
                    if answered == 0 {
                        continue 'workspaces;
                    }
                }
                Err(e) if api::is(&e, "not_member") => {
                    removed(st, &ws);
                    continue 'workspaces;
                }
                // its plan ended, or Hersir Cloud doesn't have it (now): its changes wait as they are, the others' go
                Err(e) if api::is(&e, "plan_required") || api::is(&e, "not_found") => {
                    eprintln!("hersir: a workspace takes no changes now, so they wait: {}", refused(st, e));
                    break;
                }
                Err(e) if call_refused(&e) => {
                    let error = e.code().unwrap_or("refused").to_string();
                    let line = cloud_copy::refusal_line(&error, &e.to_string());
                    for c in &out {
                        cloud_share::refuse(&st.db, &c.id, &Refusal { error: error.clone(), message: line.clone() }).map_err(core)?;
                        roll_back(st, &c.id, &error, None, &mut need_rows, &mut tables);
                    }
                    done += out.len();
                }
                Err(e) => {
                    failure = Some(refused(st, e));
                    break 'workspaces;
                }
            }
        }
        for (project_id, ids) in need_rows {
            match signed.api.project_rows(&ws, &project_id) {
                Ok(rows) => {
                    for id in ids {
                        if let Err(e) = cloud_copy::roll_back_from_rows(&st.db, &id, &rows.rows) {
                            eprintln!("hersir: putting a refused change back to Hersir Cloud's row failed: {e}");
                        }
                    }
                    tables.push("tasks".into());
                }
                Err(e) => eprintln!("hersir: reading a shared project's rows to put refused changes back failed: {e}"),
            }
        }
    }
    let _ = cloud_share::prune_sent(&st.db, ids::now_ms() - cloud_share::KEEP_SENT_MS);
    if done > 0 {
        outbox_changed(st);
    }
    for (ws, cards) in &took_cards {
        crate::claims::after_sent(st, ws, cards);
    }
    if !tables.is_empty() {
        rows_changed(st, tables.iter().map(String::as_str));
    }
    match failure {
        Some(f) => Err(f),
        None => Ok(done),
    }
}

/// A refused change goes back to the server's row here (`cloud_copy::roll_back`); one refused without its row waits in
/// `need_rows` for its project's rows.
fn roll_back(st: &AppState, id: &str, error: &str, row: Option<&serde_json::Value>, need_rows: &mut BTreeMap<String, Vec<String>>,
             tables: &mut Vec<String>) {
    match cloud_copy::roll_back(&st.db, id, error, row) {
        Ok(RollBack::Done) => tables.push("tasks".into()),
        Ok(RollBack::NeedRows { project_id }) => need_rows.entry(project_id).or_default().push(id.to_string()),
        Err(e) => eprintln!("hersir: putting a refused change back to Hersir Cloud's row failed: {e}"),
    }
}

/// A refusal of the whole call that sending again won't change: a role, a removed member, a body it doesn't take.
fn call_refused(e: &CloudError) -> bool {
    matches!(e.status(), Some(403 | 409 | 410 | 422)) && !matches!(e, CloudError::SignedOut(_) | CloudError::Removed(_))
}

/// Reads the workspace's feed after the last change seen here (`GET /workspaces/{ws}/changes`) and writes it here, capture
/// off (HT-139: other members' changes, and this computer's own with their numbers), page by page, each with the
/// workspace's new place in the feed. Away too long (`410 too_old`): each shared project's rows are loaded again, and the
/// feed is read on from there. `403 not_member`: a removal.
pub fn pull(st: &AppState, workspace_id: &str) -> Result<(), String> {
    let Some(w) = cloud_share::open_workspaces(&st.db).map_err(core)?.into_iter().find(|w| w.id == workspace_id) else { return Ok(()) };
    let signed = crate::cloud::signed(st)?;
    let mut after = w.last_seq;
    let mut reloaded = false;
    let mut tables: Vec<String> = Vec::new();
    // HT-186: the projects here that were stopped or shared again
    let mut shares: BTreeMap<String, bool> = BTreeMap::new();
    let out = loop {
        match signed.api.changes(workspace_id, after, PAGE) {
            Ok(feed) => {
                let last = feed.changes.last().map(|c| c.seq).unwrap_or(feed.last_seq).max(after);
                let incoming: Vec<Incoming> = feed.changes.iter().map(|c| Incoming {
                    seq: c.seq, id: c.id.clone(), member_id: c.member_id.clone(), agent: c.agent.clone(), tbl: c.tbl.clone(),
                    row_id: c.row_id.clone(), op: c.op.clone(), cols: c.cols.clone(),
                }).collect();
                let applied = cloud_copy::apply_changes(&st.db, workspace_id, &incoming, last).map_err(core)?;
                tables.extend(applied.tables);
                shares.extend(applied.shares);
                if feed.changes.len() < PAGE || last <= after {
                    break Ok(());
                }
                after = last;
            }
            Err(e) if api::is(&e, "too_old") && !reloaded => {
                reloaded = true;
                let projects: Vec<SharedProject> = cloud_share::shared_projects(&st.db).map_err(core)?.into_iter()
                    .filter(|p| p.workspace_id == workspace_id).collect();
                let mut from: Option<i64> = None;
                for p in projects {
                    if let Some(seq) = read_again(st, &signed.api, workspace_id, &p.project_id)? {
                        from = Some(from.map_or(seq, |f: i64| f.min(seq)));
                    }
                }
                let Some(from) = from else { break Ok(()) };
                // also back, when the place kept here is past the feed's end
                cloud_share::restart_feed(&st.db, workspace_id, from).map_err(core)?;
                after = from;
            }
            Err(e) if api::is(&e, "too_old") => break Ok(()),
            Err(e) if api::is(&e, "not_member") => {
                removed(st, workspace_id);
                break Ok(());
            }
            Err(e) => break Err(refused(st, e)),
        }
    };
    for (project_id, shared) in shares {
        if shared {
            read_again(st, &signed.api, workspace_id, &project_id)?;
        } else {
            stopped(st, &project_id);
        }
    }
    if !tables.is_empty() {
        rows_changed(st, tables.iter().map(String::as_str));
    }
    out
}

/// Loads a shared project's rows here again from Hersir Cloud: the feed's place they are as of. None when it is no longer
/// shared there (`404 not_found`): it is let go here (`stopped`).
fn read_again(st: &AppState, cloud: &gizai_cloud_client::Api, workspace_id: &str, project_id: &str) -> Result<Option<i64>, String> {
    match cloud.project_rows(workspace_id, project_id) {
        Ok(rows) => {
            load_again(st, workspace_id, project_id, &rows.rows, rows.seq)?;
            Ok(Some(rows.seq))
        }
        Err(e) if api::is(&e, "not_found") && !still_listed(cloud, workspace_id, project_id) => {
            stopped(st, project_id);
            Ok(None)
        }
        Err(e) => Err(refused(st, e)),
    }
}

/// HT-140: the claim of a card this computer holds changed (`claim.changed`): the sender checks it at once
/// (`claims::renew_due`).
pub fn claims_due(st: &AppState, task_id: &str) {
    lock(&teams(st).wake).claims.push(task_id.to_string());
    teams(st).woken.notify_all();
}

/// HT-170: the sender reads the workspace's claims at once (`claims::read_due`): for the card a `claim.changed` named
/// (`task_id`), or all of them (None: its channel joined again).
pub fn claims_read_due(st: &AppState, workspace_id: &str, task_id: Option<&str>) {
    lock(&teams(st).wake).claim_reads.push((workspace_id.to_string(), task_id.map(str::to_string)));
    teams(st).woken.notify_all();
}

/// HT-139: the workspace's members changed (`members.changed`): the sender reads them again.
pub fn members_due(st: &AppState, workspace_id: &str) {
    lock(&teams(st).wake).members.push(workspace_id.to_string());
    teams(st).woken.notify_all();
}

/// What is due once a day (HT-139): each shared project checked against Hersir Cloud's copy (`check_copy`, at most once
/// a day each, kept across restarts), and per workspace open here its members and, for owners and admins, the audit log's
/// signed heads (`done` keeps when each was last read in this run).
fn daily(st: &AppState, done: &mut HashMap<String, Instant>) {
    let Ok(signed) = crate::cloud::signed(st) else { return };
    let day = Duration::from_millis(cloud_copy::CHECK_EVERY_MS as u64);
    let mut due = |key: String| -> bool {
        if done.get(&key).is_some_and(|t| t.elapsed() < day) {
            return false;
        }
        done.insert(key, Instant::now());
        true
    };
    for w in cloud_share::open_workspaces(&st.db).unwrap_or_default() {
        if due(format!("members:{}", w.id))
            && let Err(e) = sync_members(st, &w.id)
        {
            eprintln!("hersir: reading a workspace's members failed: {e}");
        }
        if matches!(w.role.as_str(), "owner" | "admin") && due(format!("heads:{}", w.id)) {
            let since = cloud_copy::last_head_day(&st.db, &w.id).ok().flatten();
            match signed.api.audit_heads(&w.id, since.as_deref()) {
                Ok(heads) => {
                    let heads: Vec<(String, i64, String, String)> = heads.into_iter().map(|h| (h.day, h.seq, h.hash, h.sig)).collect();
                    match cloud_copy::keep_heads(&st.db, &w.id, &heads) {
                        Ok((_, 0)) => {}
                        Ok((_, differ)) => eprintln!("hersir: {differ} of {}'s audit heads came back different from the ones kept here", w.name),
                        Err(e) => eprintln!("hersir: keeping a workspace's audit heads failed: {e}"),
                    }
                }
                Err(e) => eprintln!("hersir: reading a workspace's audit heads failed: {e}"),
            }
        }
    }
    let now = ids::now_ms();
    for p in cloud_share::shared_projects(&st.db).unwrap_or_default() {
        let at = cloud_copy::checked_at(&st.db, &p.project_id).ok().flatten();
        if at.is_some_and(|a| now - a < cloud_copy::CHECK_EVERY_MS) {
            continue;
        }
        if let Err(e) = check_copy(st, &p.project_id) {
            eprintln!("hersir: the daily check of a shared project failed: {e}");
        }
    }
}

/// The audit heads kept here for an open workspace (owners and admins): read now (`daily`'s step, for tests).
pub fn keep_audit_heads(st: &AppState, workspace_id: &str) -> Result<usize, String> {
    let signed = crate::cloud::signed(st)?;
    let since = cloud_copy::last_head_day(&st.db, workspace_id).map_err(core)?;
    let heads = signed.api.audit_heads(workspace_id, since.as_deref()).map_err(|e| refused(st, e))?;
    let heads: Vec<(String, i64, String, String)> = heads.into_iter().map(|h| (h.day, h.seq, h.hash, h.sig)).collect();
    Ok(cloud_copy::keep_heads(&st.db, workspace_id, &heads).map_err(core)?.0)
}

// ---- the sender's thread ----

/// The ring: the workspace's feed moved (`ws.changed`), or the doorbell joined its channel again (None: every open
/// workspace). The sender sends and reads the feed at once.
pub fn rang(st: &AppState, workspace_id: Option<&str>) {
    lock(&teams(st).wake).rang.push(workspace_id.map(str::to_string));
    teams(st).woken.notify_all();
}

/// Starts the sender, unless it runs.
pub fn start(st: &AppState) {
    let mut thread = lock(&teams(st).thread);
    if thread.as_ref().is_some_and(|t| !t.is_finished()) {
        return;
    }
    lock(&teams(st).wake).stop = false;
    let st2 = st.clone();
    *thread = std::thread::Builder::new().name("hersir-cloud-outbox".into()).spawn(move || run(&st2)).ok();
}

/// Stops it, and waits for its thread (a send on its way ends first).
pub fn stop(st: &AppState) {
    lock(&teams(st).wake).stop = true;
    teams(st).woken.notify_all();
    if let Some(t) = lock(&teams(st).thread).take() {
        let _ = t.join();
    }
}

fn run(st: &AppState) {
    let mut seen_seq = st.db.change_seq();
    let mut last_try: Option<Instant> = None;
    let mut last_pull: Option<Instant> = None;
    let mut last_daily: Option<Instant> = None;
    let mut daily_done: HashMap<String, Instant> = HashMap::new();
    let mut failed = false;
    let mut last_renew: Option<Instant> = None;
    loop {
        type Woken = (Vec<Option<String>>, Vec<String>, Vec<String>, Vec<(String, Option<String>)>);
        let (rang, members, claims, claim_reads): Woken = {
            let t = teams(st);
            let mut wake = lock(&t.wake);
            if wake.stop {
                return;
            }
            if wake.rang.is_empty() && wake.members.is_empty() && wake.claims.is_empty() && wake.claim_reads.is_empty() {
                wake = t.woken.wait_timeout(wake, TICK).map(|(g, _)| g).unwrap_or_else(|p| p.into_inner().0);
            }
            if wake.stop {
                return;
            }
            (std::mem::take(&mut wake.rang), std::mem::take(&mut wake.members), std::mem::take(&mut wake.claims),
             std::mem::take(&mut wake.claim_reads))
        };
        let open = match cloud_share::open_workspaces(&st.db) {
            Ok(o) => o,
            Err(e) => {
                eprintln!("hersir: reading the workspaces open here failed: {e}");
                continue;
            }
        };
        if open.is_empty() {
            continue;
        }
        // HT-140: the claims of live runs: renewed every 5 minutes and after a reconnect, a claim that changed at once
        let reconnect = rang.iter().any(Option::is_none);
        // HT-170: at start, after a reconnect and on this clock, every open workspace's claims are read too (below)
        let clock = reconnect || last_renew.is_none_or(|t| t.elapsed() >= crate::claims::RENEW_EVERY);
        if clock {
            last_renew = Some(Instant::now());
            crate::claims::renew_due(st, None);
        } else if !claims.is_empty() {
            crate::claims::renew_due(st, Some(&claims));
        }
        // HT-139: members changed, or a reconnect: they are read again
        let mut synced: Vec<String> = Vec::new();
        for id in members.into_iter().chain(open.iter().filter(|_| reconnect).map(|w| w.id.clone())) {
            if synced.contains(&id) || !open.iter().any(|w| w.id == id) {
                continue;
            }
            if let Err(e) = sync_members(st, &id) {
                eprintln!("hersir: reading a workspace's members failed: {e}");
            }
            synced.push(id);
        }
        let seq = st.db.change_seq();
        let wrote = seq != seen_seq;
        seen_seq = seq;
        let due = last_try.is_none_or(|t| t.elapsed() >= EVERY);
        // HT-139: without a ring the feed is read every 30 seconds too (research 3.1)
        let pull_due = last_pull.is_none_or(|t| t.elapsed() >= EVERY);
        if !rang.is_empty() || due || pull_due || (wrote && !failed) {
            last_try = Some(Instant::now());
            failed = match send_now(st) {
                Ok(_) => false,
                Err(e) => {
                    eprintln!("hersir: sending shared projects' changes to Hersir Cloud failed, so they wait: {e}");
                    true
                }
            };
            let mut wanted: Vec<String> = Vec::new();
            // signed out: nothing to read until this computer signs in again (the ring brings it then)
            let signed_in = crate::cloud::signed(st).is_ok();
            if pull_due && signed_in {
                last_pull = Some(Instant::now());
                wanted.extend(open.iter().map(|w| w.id.clone()));
            }
            for ws in rang {
                match ws {
                    Some(id) => wanted.push(id),
                    None => wanted.extend(open.iter().map(|w| w.id.clone())),
                }
            }
            let mut pulled: Vec<String> = Vec::new();
            for id in wanted.into_iter().filter(|id| signed_in && open.iter().any(|w| &w.id == id)) {
                if pulled.contains(&id) {
                    continue;
                }
                if let Err(e) = pull(st, &id) {
                    eprintln!("hersir: reading a workspace's changes failed: {e}");
                }
                pulled.push(id);
            }
            // HT-139: the daily jobs, looked at once an hour
            if signed_in && last_daily.is_none_or(|t| t.elapsed() >= DAILY_LOOK) {
                last_daily = Some(Instant::now());
                daily(st, &mut daily_done);
            }
        }
        // HT-170: other computers' claims, after the feed (a card taken as it came is here by then)
        if (clock || !claim_reads.is_empty()) && crate::cloud::signed(st).is_ok() {
            let ids: Vec<String> = open.iter().map(|w| w.id.clone()).collect();
            crate::claims::read_due(st, &ids, clock, claim_reads);
        }
    }
}

// ---- the commands (research 5.3: `src/api.ts` names them) ----

type R<T> = Result<T, String>;

async fn off<T: Send + 'static>(st: &AppState, f: impl FnOnce(&AppState) -> R<T> + Send + 'static) -> R<T> {
    let st = st.clone();
    tauri::async_runtime::spawn_blocking(move || f(&st)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn workspaces(st: tauri::State<'_, AppState>) -> R<Vec<Workspace>> {
    off(&st, list).await
}

#[tauri::command]
pub async fn workspace_open(st: tauri::State<'_, AppState>, workspace_id: String) -> R<()> {
    off(&st, move |st| open(st, &workspace_id)).await
}

#[tauri::command]
pub async fn workspace_close(st: tauri::State<'_, AppState>, workspace_id: String) -> R<()> {
    off(&st, move |st| close(st, &workspace_id)).await
}

#[tauri::command]
pub async fn share_project(st: tauri::State<'_, AppState>, project_id: String, workspace_id: String) -> R<()> {
    off(&st, move |st| share(st, &project_id, &workspace_id)).await
}

#[tauri::command]
pub async fn unshare_project(st: tauri::State<'_, AppState>, project_id: String) -> R<()> {
    off(&st, move |st| unshare(st, &project_id)).await
}

#[tauri::command]
pub async fn shared_projects(st: tauri::State<'_, AppState>) -> R<Vec<SharedProject>> {
    off(&st, shared).await
}

#[tauri::command]
pub async fn outbox(st: tauri::State<'_, AppState>) -> R<Vec<OutboxItem>> {
    off(&st, outbox_items).await
}

#[tauri::command]
pub async fn outbox_retry(st: tauri::State<'_, AppState>, id: String) -> R<()> {
    off(&st, move |st| retry(st, &id)).await
}

#[tauri::command]
pub async fn outbox_drop(st: tauri::State<'_, AppState>, id: String) -> R<()> {
    off(&st, move |st| drop_item(st, &id)).await
}

/// HT-139: **Open on this computer** (HOST_ONLY: it downloads a workspace's project to this computer). HT-171: `auto`, the
/// column ids whose agents start its cards by themselves here (Starts cards by itself); none when left out.
#[tauri::command]
pub async fn open_shared_project(st: tauri::State<'_, AppState>, workspace_id: String, project_id: String, folder: String,
                                 columns: BTreeMap<String, Vec<String>>, auto: Option<Vec<String>>) -> R<()> {
    off(&st, move |st| open_shared_auto(st, &workspace_id, &project_id, &folder, columns, auto.unwrap_or_default())).await
}

/// HT-142: the projects the workspace shares, for **Open on this computer**. ALLOWED: it only reads.
#[tauri::command]
pub async fn workspace_projects(st: tauri::State<'_, AppState>, workspace_id: String) -> R<Vec<WorkspaceProject>> {
    off(&st, move |st| projects_of(st, &workspace_id)).await
}

/// HT-142: a shared card's description or acceptance criteria that Hersir Cloud refused because someone changed it
/// meanwhile, with your text; None when there is none. ALLOWED: it only reads.
#[tauri::command]
pub async fn card_conflict(st: tauri::State<'_, AppState>, task_id: String) -> R<Option<cloud_share::CardConflict>> {
    off(&st, move |st| cloud_share::card_conflict(&st.db, &task_id).map_err(core)).await
}

/// HT-171: a shared card's run summaries (`run_summaries`, a teammate's from Hersir Cloud's rows), newest first, for a
/// teammate's run on the card ("Frontend Agent for Ben Smit is working · 12 min"). ALLOWED: it only reads.
#[tauri::command]
pub async fn card_run_summaries(st: tauri::State<'_, AppState>, task_id: String) -> R<Vec<cloud_share::RunSummary>> {
    off(&st, move |st| cloud_share::run_summaries(&st.db, &task_id).map_err(core)).await
}

/// HT-139: the workspace's members, each a person actor here, yours marked.
#[tauri::command]
pub async fn members(st: tauri::State<'_, AppState>, workspace_id: String) -> R<Vec<Member>> {
    off(&st, move |st| members_of(st, &workspace_id)).await
}

/// HT-140: **Take**: this computer claims the shared card on Hersir Cloud, and its agents may run it ("Taken by Ana on PC"
/// when another computer holds it). ALLOWED, like Run.
#[tauri::command]
pub async fn take_card(st: tauri::State<'_, AppState>, task_id: String) -> R<CardClaim> {
    off(&st, move |st| crate::claims::take(st, &task_id)).await
}

/// HT-140: **Release**: this computer lets the shared card go, and its agents leave it. ALLOWED.
#[tauri::command]
pub async fn release_card(st: tauri::State<'_, AppState>, task_id: String) -> R<()> {
    off(&st, move |st| crate::claims::release(st, &task_id)).await
}

/// HT-140: whose the shared card's claim is, as this computer knows it; None when nothing is known. ALLOWED.
#[tauri::command]
pub async fn card_claim(st: tauri::State<'_, AppState>, task_id: String) -> R<Option<CardClaim>> {
    off(&st, move |st| crate::claims::card_claim(st, &task_id)).await
}
