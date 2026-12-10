//! A host's directory (GA-374; research 3.11, *How a device finds your hosts and their projects*, and A1; 5.8's
//! `remote_directory`): its name and its projects, and nothing else, no cards, comments, chats or runs (A3).
//!
//! - **The host** answers `remote_directory {}` with `{ "host": { "id", "name", "app_version" }, "projects": [{ "id",
//!   "key", "name", "color", "teamId", "repoUrl" }] }` (`of_this`).
//! - **A device** asks for it when a session with the host starts, and again when the host's `rows-changed` names
//!   `projects` (`refresh`); it keeps that list, and only that list, in `remote_hosts.directory_json` (this computer's
//!   table, never backed up as the host's data). The rail and an offline host's page show its projects from it.
//! - **The same repository on two computers (A1)**: `repo_elsewhere(repoUrl)` finds the projects in the paired hosts'
//!   directories with the same repository (`host/owner/repo`, in lowercase, without `.git`), for the project form's note.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{hosts_changed, noise, now, pairing};
use crate::AppState;

/// How long a device waits for a host's directory.
const LIMIT: std::time::Duration = std::time::Duration::from_secs(30);

/// A project in a host's directory, as the session carries it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Listed {
    pub id: String,
    pub key: String,
    pub name: String,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub team_id: Option<String>,
    #[serde(default)]
    pub repo_url: Option<String>,
}

/// `remote_directory` on this host: its id, name and version, and its projects.
pub fn of_this(st: &AppState) -> Value {
    let projects: Vec<Listed> = gizai_core::projects::list(&st.db).unwrap_or_default().into_iter()
        .map(|p| Listed { id: p.id, key: p.key, name: p.name, color: p.color, team_id: p.team_id, repo_url: p.repo_url })
        .collect();
    json!({
        "host": { "id": st.db.device_id().to_string(), "name": crate::cloud::computer_name(st), "app_version": env!("CARGO_PKG_VERSION") },
        "projects": projects,
    })
}

/// A host's directory as this device keeps it: the host's name and its projects' fields, nothing else.
fn kept(answer: &Value) -> Option<(Option<String>, Value)> {
    let projects: Vec<Listed> = serde_json::from_value(answer.get("projects")?.clone()).ok()?;
    let name = answer.get("host").and_then(|h| h.get("name")).and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty())
        .map(|n| n.chars().take(255).collect());
    Some((name, json!({ "projects": projects })))
}

/// Asks a host for its directory and keeps it (with the host's name, when it changed). Off the doorbell's thread.
pub(crate) fn refresh(st: &AppState, host_id: &str) {
    let (st, host_id) = (st.clone(), host_id.to_ascii_lowercase());
    let _ = std::thread::Builder::new().name("hersir-remote-directory".into()).spawn(move || {
        match noise::call(&st, &host_id, "remote_directory", &json!({}), LIMIT) {
            Ok(answer) => {
                if keep(&st, &host_id, &answer) {
                    hosts_changed(&st);
                }
            }
            // an older host doesn't know it: its projects stay as they were
            Err(e) => eprintln!("hersir: reading another computer's projects failed: {e}"),
        }
    });
}

/// Keeps a host's `remote_directory` answer: whether it changed anything.
pub fn keep(st: &AppState, host_id: &str, answer: &Value) -> bool {
    let Some((name, dir)) = kept(answer) else { return false };
    let Some(h) = pairing::host(st, host_id) else { return false };
    let text = dir.to_string();
    let name = name.unwrap_or(h.name.clone());
    if h.directory_json.as_deref() == Some(text.as_str()) && name == h.name {
        return false;
    }
    st.db.write(None, |w| {
        w.conn().execute("UPDATE remote_hosts SET directory_json = ?1, directory_at = ?2, name = ?3 WHERE host_id = ?4",
                         rusqlite::params![text, now(), name, h.host_id])?;
        Ok(())
    }).is_ok()
}

/// A host's `rows-changed` (this device watches the host its window shows): its directory again when it names projects.
pub(crate) fn heard(st: &AppState, host_id: &str, events: &[(String, Value)]) {
    let projects = events.iter().any(|(name, payload)| name == "rows-changed" && payload.get("table").and_then(Value::as_str) == Some("projects"));
    if projects {
        refresh(st, host_id);
    }
}

/// A repository link as research 3.11's A1 compares them: `host/owner/repo`, in lowercase, without a scheme, a user,
/// a port, `www.` or `.git`, for https, ssh and scp-style (`git@github.com:owner/repo.git`) links alike.
pub fn repo_key(url: &str) -> Option<String> {
    let u = url.trim().to_ascii_lowercase();
    let u = u.strip_prefix("git+").unwrap_or(&u);
    let rest = match u.split_once("://") {
        Some((_, rest)) => rest.to_string(),
        // scp-style: user@host:owner/repo
        None => match u.split_once(':') {
            Some((host, path)) if !host.contains('/') => format!("{host}/{}", path.trim_start_matches('/')),
            _ => u.to_string(),
        },
    };
    let rest = rest.split(['?', '#']).next().unwrap_or_default();
    let (host, path) = rest.split_once('/')?;
    let host = host.rsplit('@').next().unwrap_or(host);
    let host = host.split(':').next().unwrap_or(host);
    let host = host.strip_prefix("www.").unwrap_or(host);
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path).trim_end_matches('/');
    if host.is_empty() || !path.contains('/') {
        return None;
    }
    Some(format!("{host}/{path}"))
}

/// A project of another computer with the same repository (`RepoElsewhere`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoElsewhere {
    pub host_id: String,
    pub host_name: String,
    /// The host's state now: "connected", "offline", … (`Host`'s).
    pub host_state: String,
    pub offline_since: Option<i64>,
    pub project_id: String,
    pub key: String,
    pub name: String,
}

/// `repo_elsewhere(repoUrl)`: the projects of the paired hosts' directories with this repository, this computer's own
/// projects left out; each host in the order of `hosts`.
pub fn find(st: &AppState, repo_url: &str) -> Vec<RepoElsewhere> {
    let Some(want) = repo_key(repo_url) else { return vec![] };
    let mut out = vec![];
    for h in super::host_list(st).into_iter().filter(|h| h.state != "this") {
        for p in &h.projects {
            if p.repo_url.as_deref().and_then(repo_key).as_deref() == Some(want.as_str()) {
                out.push(RepoElsewhere {
                    host_id: h.id.clone(),
                    host_name: h.name.clone(),
                    host_state: h.state.clone(),
                    offline_since: h.offline_since,
                    project_id: p.id.clone(),
                    key: p.key.clone(),
                    name: p.name.clone(),
                });
            }
        }
    }
    out
}

/// `repo_elsewhere`: the window's own (the project form's note under *Folder*), whichever workspace it shows.
#[tauri::command]
pub async fn repo_elsewhere(st: tauri::State<'_, AppState>, repo_url: String) -> Result<Vec<RepoElsewhere>, String> {
    let st = st.inner().clone();
    tauri::async_runtime::spawn_blocking(move || Ok(find(&st, &repo_url))).await.map_err(|e| e.to_string())?
}
