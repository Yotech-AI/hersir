//! HT-111: feature batches in the app (the rules are `gizai_core::batches`'). Making a batch pushes its feature branch
//! (`hersir/batch-<slug>`) to GitHub from the project's main branch just fetched; a card of a batch, and the batch's QA card,
//! start from the feature branch (`project_for`) and hear how the batch works in "How this run works" (`run_lines`). When a
//! card's builder is done, Hersir merges its pull request into the feature branch (`after_builder`, `pulls::merge_into_batch`)
//! and the next card starts; once the last card is merged there, Hersir makes the batch's QA card in Testing (`qa_card_if_due`).
//! QA's fail sends the cards it names back to their builders (`after_qa_fail`); QA's pass opens one pull request from the
//! feature branch into main, as after any QA pass (`pulls::open_after_qa`), and its merge moves every card of the batch on
//! (`gizai_core::pulls::merged`).
use std::path::PathBuf;

use gizai_agents::{prompt, worktree};
use gizai_core::batches::{self, Batch, Role};
use gizai_core::model::Project;
use gizai_core::{projects, tasks};
use tauri::{AppHandle, Runtime, State};

use crate::AppState;
use crate::runs::Note;

type R<T> = Result<T, String>;

fn err(e: gizai_core::Error) -> String {
    match e {
        gizai_core::Error::NotFound(what) => format!("{what} was not found"),
        other => other.to_string(),
    }
}

/// The agents take their next cards (a batch's first card may start now, or the next one after a merge).
fn pull_soon(st: &AppState) {
    if tokio::runtime::Handle::try_current().is_err() {
        return;
    }
    let st = st.clone();
    tokio::spawn(async move { crate::runs::pull(&st).await; });
}

/// Makes the batch `name` of the project `project_id` with the cards `cards` (their ids, in order), as `actor` (a Coordinator,
/// or you): checks it (`batches::plan`: a refused card says why, and nothing changes), fetches the project's main branch and
/// pushes the feature branch there to GitHub (`worktree::push_new_branch`: refused when GitHub has that branch already), then
/// saves it (`batches::create`). Its first card may start at once.
pub async fn create(st: &AppState, actor: &str, project_id: &str, name: &str, cards: &[String]) -> R<Batch> {
    let (st2, project_id2, name2, cards2) = (st.clone(), project_id.to_string(), name.to_string(), cards.to_vec());
    let plan = tokio::task::spawn_blocking(move || batches::plan(&st2.db, &project_id2, &name2, &cards2))
        .await.map_err(|e| e.to_string())?.map_err(err)?;
    let project = projects::get(&st.db, project_id).map_err(err)?;
    let (st2, branch) = (st.clone(), plan.branch.clone());
    tokio::task::spawn_blocking(move || push_feature_branch(&st2, &project, &branch)).await.map_err(|e| e.to_string())?
        .map_err(|why| format!("Couldn't make the batch's feature branch {}: {why}. Nothing changed.", plan.branch))?;
    let id = batches::create(&st.db, actor, &plan).map_err(err)?;
    (st.notify)(Note::RowsChanged("tasks"));
    pull_soon(st);
    batches::get(&st.db, &id).map_err(err)
}

/// The feature branch `branch` of a batch of `project`, made on GitHub from the project's main branch just fetched (blocking:
/// it talks to the remote).
fn push_feature_branch(st: &AppState, project: &Project, branch: &str) -> R<()> {
    let repo = PathBuf::from(project.repo_path.clone().filter(|p| !p.trim().is_empty()).ok_or("the project has no local repository")?);
    let link = project.repo_url.as_deref().and_then(|u| gizai_core::repo_url::normalize(u).ok().flatten()).ok_or("the project has no GitHub link")?;
    let start = crate::git::start_point(project, &repo, Some(crate::git::START_FETCH_LIMIT)).map_err(crate::pulls::plain)?;
    let over = crate::pulls::push_over_for(st, &link.provider)?;
    worktree::push_new_branch(&repo, &crate::pulls::push_to(&repo, &link.url), &start, branch, &over).map_err(crate::pulls::plain)
}

/// Adds the card `task_id` to the batch `batch_id`, at its end, as `actor` (`batches::add`).
pub fn add(st: &AppState, actor: &str, batch_id: &str, task_id: &str) -> R<Batch> {
    batches::add(&st.db, actor, batch_id, task_id).map_err(err)?;
    (st.notify)(Note::RowsChanged("tasks"));
    pull_soon(st);
    batches::get(&st.db, batch_id).map_err(err)
}

/// Takes the card `task_id` out of its batch, as `actor` (`batches::remove`): the card after it may start now.
pub fn remove(st: &AppState, actor: &str, task_id: &str) -> R<()> {
    batches::remove(&st.db, actor, task_id).map_err(err)?;
    (st.notify)(Note::RowsChanged("tasks"));
    pull_soon(st);
    Ok(())
}

/// The project as a card's run sees it: for a card of a batch and for its QA card, the batch's feature branch is the branch it
/// starts from and pushes onto (its `default_branch`); any other card's project as it is.
pub fn project_for(st: &AppState, task_id: &str, project: &Project) -> Project {
    match batches::of_task(&st.db, task_id).ok().flatten() {
        Some((b, _)) => Project { default_branch: b.branch, ..project.clone() },
        None => project.clone(),
    }
}

/// What "How this run works" says to a run on a card of a batch (`prompt::with_batch`); None for a card in no batch. `from`: the
/// feature branch as just fetched; `main`: the project's main branch as just fetched.
pub fn run_lines(st: &AppState, task_id: &str, from: &str, main: &str) -> Option<prompt::BatchRun> {
    let (b, role) = batches::of_task(&st.db, task_id).ok().flatten()?;
    Some(prompt::BatchRun { cards: b.identifiers(), name: b.name, branch: b.branch, qa: role == Role::Qa, from: from.to_string(), main: main.to_string() })
}

/// After a builder's `ready_for_testing` on a card of a batch: Hersir merges its pull request into the feature branch
/// (`pulls::merge_into_batch`); once it is merged there, the batch's QA card is made when every card is merged
/// (`qa_card_after`), and the agents take their next cards (the batch's next card starts from the updated feature branch).
pub async fn after_builder(st: &AppState, task_id: &str) {
    if let crate::pulls::IntoBatch::Merged { .. } = crate::pulls::merge_into_batch(st, task_id).await {
        qa_card_after(st, task_id);
    }
    (st.notify)(Note::RowsChanged("tasks"));
    pull_soon(st);
}

/// After the card `task_id` of a batch was merged into the batch's feature branch, by Hersir or by a person on GitHub (the PR
/// check sees it): the batch's QA card, when every card is in now (`qa_card_if_due`). Nothing for any other card.
pub fn qa_card_after(st: &AppState, task_id: &str) {
    if let Ok(Some((b, Role::Card))) = batches::of_task(&st.db, task_id) {
        qa_card_if_due(st, &b.id);
    }
}

/// Makes the batch's QA card once every card of the batch is merged into its feature branch (`batches::make_qa_card`), as the
/// project's Coordinator (else you), owned by you, who review its pull request into main.
pub fn qa_card_if_due(st: &AppState, batch_id: &str) {
    let Ok(b) = batches::get(&st.db, batch_id) else { return };
    if !b.all_merged() || b.qa_task_id.is_some() {
        return;
    }
    let actor = gizai_core::coordinator::of(&st.db, &b.project_id).ok().flatten().map(|m| m.actor_id).unwrap_or_else(|| st.you_id.clone());
    match batches::make_qa_card(&st.db, batch_id, &actor, Some(&st.you_id)) {
        Ok(Some(id)) => {
            let identifier = tasks::get(&st.db, &id).map(|t| t.identifier).unwrap_or_default();
            eprintln!("hersir: every card of the batch {} is merged into {}: {identifier} tests it", b.name, b.branch);
            (st.notify)(Note::RowsChanged("tasks"));
        }
        Ok(None) => {}
        Err(e) => eprintln!("hersir: making the QA card of the batch {} failed: {e}", b.name),
    }
}

/// After QA's `qa_fail` on a batch's QA card `task_id` (its run `run_id`, by the QA agent `agent`): the cards its `issues` (else
/// its `summary`) name go back to their builders with QA's words about them (`batches::qa_failed`); the QA card waits in Testing
/// until they are merged into the feature branch again. Then the agents take their next cards.
pub fn after_qa_fail(st: &AppState, agent: &str, run_id: &str, task_id: &str, issues: &[String], summary: &str) {
    match batches::qa_failed(&st.db, agent, task_id, Some(run_id), issues, summary) {
        Ok(Some(done)) if done.sent_back.is_empty() => {
            eprintln!("hersir: QA failed the batch {} without naming its cards: its QA card waits for a decision", done.batch);
        }
        Ok(Some(_)) | Ok(None) => {}
        Err(e) => eprintln!("hersir: sending the cards of a failed batch back to their builders failed: {e}"),
    }
    (st.notify)(Note::RowsChanged("tasks"));
    (st.notify)(Note::RowsChanged("comments"));
    pull_soon(st);
}

/// The ref a fetched branch name is shown as in a prompt: refs/remotes/origin/main → origin/main.
pub fn shown_ref(r: &str) -> String {
    r.strip_prefix("refs/remotes/").or_else(|| r.strip_prefix("refs/")).unwrap_or(r).to_string()
}

/// A card reference (an identifier like HT-12, or a card's id) as the card's id.
fn card_id(st: &AppState, r: &str) -> R<String> {
    tasks::id_of(&st.db, r.trim()).or_else(|_| tasks::get(&st.db, r.trim()).map(|t| t.id)).map_err(|_| format!("card {r} was not found"))
}

// ---- the window's commands ----

/// HT-111: the batches of a project (or of every project), the newest first, each with its cards in order and its QA card.
#[tauri::command]
pub async fn list_batches(st: State<'_, AppState>, project_id: Option<String>) -> R<Vec<Batch>> {
    let st = st.inner().clone();
    tauri::async_runtime::spawn_blocking(move || batches::list(&st.db, project_id.as_deref().filter(|p| !p.is_empty())).map_err(err))
        .await.map_err(|e| e.to_string())?
}

/// HT-111: makes a batch of `card_ids` (identifiers like HT-12, or ids, in order) in the project, named `name`, as you.
#[tauri::command]
pub async fn create_batch(st: State<'_, AppState>, project_id: String, name: String, card_ids: Vec<String>) -> R<Batch> {
    let st = st.inner().clone();
    let cards = card_ids.iter().map(|c| card_id(&st, c)).collect::<R<Vec<_>>>()?;
    let you = st.you_id.clone();
    create(&st, &you, &project_id, &name, &cards).await
}

/// HT-111: adds a card (an identifier or an id) to a batch, at its end, as you.
#[tauri::command]
pub async fn add_to_batch<Rt: Runtime>(_app: AppHandle<Rt>, st: State<'_, AppState>, batch_id: String, card_id: String) -> R<Batch> {
    let st = st.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let id = self::card_id(&st, &card_id)?;
        let you = st.you_id.clone();
        add(&st, &you, &batch_id, &id)
    }).await.map_err(|e| e.to_string())?
}

/// HT-111: takes a card (an identifier or an id) out of its batch, as you.
#[tauri::command]
pub async fn remove_from_batch<Rt: Runtime>(_app: AppHandle<Rt>, st: State<'_, AppState>, card_id: String) -> R<()> {
    let st = st.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let id = self::card_id(&st, &card_id)?;
        let you = st.you_id.clone();
        remove(&st, &you, &id)
    }).await.map_err(|e| e.to_string())?
}
