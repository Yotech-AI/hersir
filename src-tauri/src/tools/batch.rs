//! HT-111: a Coordinator's feature batches (`crate::batches`, `gizai_core::batches`). create_batch makes one of its project's
//! cards, in order, on a feature branch Hersir pushes to GitHub; add_to_batch puts one more card at its end; remove_from_batch
//! takes a card out. Each is its own project's only (`coordinated::touches`), and the Chief's own chat turns hand it on.
use gizai_core::batches::{self, Batch};
use serde_json::{Value, json};

use super::{Args, Cx, err, resolve};

/// A batch as the tools answer it: its name, feature branch, cards in order (each merged into the feature branch or not) and QA card.
fn shown(b: &Batch) -> Value {
    json!({
        "batch": b.name, "branch": b.branch,
        "cards": b.cards.iter().map(|c| json!({
            "task": c.identifier, "title": c.title, "column": c.column, "merged_into_branch": c.merged, "hold": c.hold,
        })).collect::<Vec<_>>(),
        "qa_task": b.qa_task, "merged_into_main": b.merged_at.is_some(),
    })
}

pub(crate) async fn create_batch(cx: &Cx<'_>, a: &Args) -> Result<Value, String> {
    let p = resolve::project(cx, &a.req("project")?)?;
    let name = a.req("name")?;
    let cards = resolve::task_ids(cx, &a.list("cards").unwrap_or_default())?;
    let b = crate::batches::create(cx.st, cx.actor, &p.id, &name, &cards).await?;
    Ok(json!({ "ok": true, "made": shown(&b),
        "next": "Its first card starts from the feature branch; Hersir merges each card into it when its builder is done, then makes the batch's QA card." }))
}

pub(crate) fn add_to_batch(cx: &Cx, a: &Args) -> Result<Value, String> {
    let t = resolve::task(cx, &a.req("task")?)?;
    let b = batches::find(cx.db(), t.project_id.as_deref(), &a.req("batch")?).map_err(err)?;
    let b = crate::batches::add(cx.st, cx.actor, &b.id, &t.id)?;
    Ok(json!({ "ok": true, "batch": shown(&b) }))
}

pub(crate) fn remove_from_batch(cx: &Cx, a: &Args) -> Result<Value, String> {
    let t = resolve::task(cx, &a.req("task")?)?;
    let (b, _) = batches::of_task(cx.db(), &t.id).map_err(err)?.ok_or_else(|| format!("{} is in no batch. Nothing changed.", t.identifier))?;
    crate::batches::remove(cx.st, cx.actor, &t.id)?;
    let b = batches::get(cx.db(), &b.id).map_err(err)?;
    Ok(json!({ "ok": true, "removed": t.identifier, "batch": shown(&b) }))
}
