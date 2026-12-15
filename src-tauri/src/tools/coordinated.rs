//! HT-44: what a project's Coordinator may do with Hersir's tools (`call_scoped`, for a call whose token carries its project,
//! `GizaiTools::project`, or one in its own thread). It reads every project, and changes only its own: a call that changes a
//! card, a doc, a decision, a run, a merge, a file or a checkout of another project is refused (`other_project`), and so is
//! each of the Chief's own tools (`CHIEFS`, `chiefs`). Refused at once, before a call could be kept for the user's Approve,
//! and nothing changes. A reference the check can't resolve is left to the tool, which says why it can't either.
use super::{Args, Cx, err, resolve, write};

/// The Chief's own tools: the team, clients, projects, people and the board's columns and labels. A Coordinator says in its
/// answer what it needs instead (`chiefs`). HT-45: and handing work to a Coordinator (hand_to_coordinator). HT-113: and the team
/// rules (set_team_rules).
pub(crate) const CHIEFS: [&str; 13] = ["create_client", "update_client", "save_contact", "create_project", "create_agent", "update_agent",
    "set_agent_status", "add_column", "set_column", "save_label", "add_person", super::HAND_TO_COORDINATOR, super::SET_TEAM_RULES];

/// Why a Coordinator can't use the Chief's tool `tool`, word for word as the card has it.
pub(crate) fn chiefs(tool: &str) -> String {
    format!("{tool} is the Chief's: say in your answer what you need.")
}

/// Why the Coordinator of `own` (its key) can't use `tool` on the project `other` (its key), word for word as the card has it.
pub(crate) fn other_project(tool: &str, own: &str, other: &str) -> String {
    format!("{tool} is refused: you coordinate {own}. Say in your answer what {other} needs, and the Chief hands it on.")
}

/// Refuses the call `name` (with its arguments `a`) from the Coordinator of the project `project_id` when it is one of the
/// Chief's tools, or when it changes something of another project.
pub(crate) fn check(cx: &Cx, project_id: &str, name: &str, a: &Args) -> Result<(), String> {
    if CHIEFS.contains(&name) {
        return Err(chiefs(name));
    }
    let Ok(touched) = touches(cx, name, a) else { return Ok(()) };
    let key_of = |id: &str| gizai_core::projects::get(cx.db(), id).map(|p| p.key).map_err(err);
    for p in touched {
        match p {
            Touch::Project(p) if p == project_id => {}
            Touch::Project(p) => return Err(other_project(name, &key_of(project_id)?, &key_of(&p)?)),
            Touch::NoProject => return Err(other_project(name, &key_of(project_id)?, "another project")),
            Touch::Client => return Err(chiefs(name)),
        }
    }
    Ok(())
}

/// What a call changes, as far as a Coordinator's scope goes.
enum Touch {
    /// Something of this project (its id): a card, a doc, a decision, a run, a merge, a file or a checkout.
    Project(String),
    /// A card that is in no project.
    NoProject,
    /// A client (attach_file's client): the Chief's.
    Client,
}

fn of_task(t: &gizai_core::model::Task) -> Touch {
    t.project_id.clone().map_or(Touch::NoProject, Touch::Project)
}

/// What the call `name` changes; nothing for a tool that only reads or changes no project's things (memory, ask_you).
fn touches(cx: &Cx, name: &str, a: &Args) -> Result<Vec<Touch>, String> {
    let project = |k: &str| -> Result<Vec<Touch>, String> { Ok(vec![Touch::Project(resolve::project(cx, &a.req(k)?)?.id)]) };
    let task = |k: &str| -> Result<Vec<Touch>, String> { Ok(vec![of_task(&resolve::task(cx, &a.req(k)?)?)]) };
    Ok(match name {
        "create_task" | "update_project" | "create_doc" | "record_decision" | "update_checkout" => project("project")?,
        "update_task" | "move_task" | "comment_on_task" | "continue_agent_run" | "start_agent_run" | "stop_agent_run" | "merge_pull_request" =>
            task("task")?,
        // HT-111: a batch is one project's: the project and every card it names; add_to_batch finds the batch in the card's project
        "add_to_batch" | "remove_from_batch" => task("task")?,
        "create_batch" => {
            let mut out = project("project")?;
            for r in a.list("cards").unwrap_or_default() {
                out.push(of_task(&resolve::task(cx, &r)?));
            }
            out
        }
        "archive_tasks" => {
            let targets = write::archive_targets(cx, a)?;
            let mut out: Vec<Touch> = targets.cards.iter().map(of_task).collect();
            if let Some(p) = targets.all_done.as_ref().and_then(|d| d.project.as_ref()) {
                out.push(Touch::Project(p.id.clone()));
            }
            out
        }
        "restore_tasks" => a.list("tasks").unwrap_or_default().iter().map(|r| resolve::task(cx, r).map(|t| of_task(&t)))
            .collect::<Result<Vec<_>, _>>()?,
        "write_doc" => {
            let in_project = a.opt("project").map(|p| resolve::project(cx, &p)).transpose()?;
            let doc = resolve::doc(cx, &a.req("doc")?, in_project.as_ref())?;
            vec![doc.project_id.map_or(Touch::NoProject, Touch::Project)]
        }
        "attach_file" => match (a.opt("task"), a.opt("project"), a.opt("client")) {
            (Some(_), _, _) => task("task")?,
            (None, Some(_), _) => project("project")?,
            (None, None, Some(_)) => vec![Touch::Client],
            _ => vec![],
        },
        _ => vec![],
    })
}
