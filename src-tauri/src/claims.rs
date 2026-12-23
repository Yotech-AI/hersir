//! HT-140: Take and claims on this computer (research 3.3, 3.8, 5.3 and phase 3's rules; the contract with HC-d): only the
//! computer that took a shared card runs it. What is known of each card's claim is kept by `gizai_core::cloud_claims`.
//!
//! - **Take** (`take`, `takeCard`): this computer claims the card on Hersir Cloud (`POST /workspaces/{ws}/claims` without a
//!   run). Exactly one of two takes at once wins; the other gets "Taken by Ana on PC" and its agents leave the card. A card
//!   you assign to yourself in Hersir is taken at once, once Hersir Cloud took the change (`after_sent`); one assigned to
//!   you from elsewhere waits for your Take. **Release** (`release`, `releaseCard`) lets it go here; so does assigning it to
//!   another member here. **Whose** (`card_claim`, `cardClaim`): what is known here, None when nothing is.
//! - **A claim before every run** (`before_run`, `run_started`): a shared card starts only when it is this computer's
//!   (`cloud_claims::mine`) and Hersir Cloud gave the claim, before its worktree is made; the run's id goes with it once
//!   the run is recorded. Offline, signed out or taken by another computer: it doesn't start.
//! - **Renewed while it runs** (`renew_due`, every 5 minutes on the sender's thread, and at once after a reconnect or a
//!   `claim.changed` for a card this computer holds): `PUT …/claims/{task_id}` for each run that is live, naming it. Offline,
//!   the run goes on. **Released when it ends** (`run_ended`): `DELETE …/claims/{task_id}`; the card stays taken here, so the agent of its
//!   next column claims it again. A release that couldn't go is tried again on the next renewal.
//! - **A claim that lapsed while offline** (3.3): when Hersir Cloud says another computer holds the card now, the run (if it
//!   still goes) stops, its worktree and branch stay, and it says so: "Your run on HT-12 went on while you were offline, but
//!   Ben took the card. Its branch is kept." The card is that computer's from then on.
//! - **Another computer's Take** (HT-170, `read`): Hersir Cloud's list of a workspace's claims (`GET /workspaces/{ws}/claims`)
//!   is read for each workspace open here at start, after a reconnect and on the renew clock (`RENEW_EVERY`), and at once
//!   after a `claim.changed` (just the cards it names); another computer's claim of a card here is kept with its member,
//!   computer name and lease (`cardClaim`: "Taken by Ben on Laptop", and this computer's agents leave the card), and one
//!   released or lapsed there is forgotten.
//! - **Events**: `claims-changed`, with the card's id (None: several).
//!
//! Usable without a Tauri app (tests): everything here blocks; the commands run it off the main thread.
use std::collections::BTreeMap;
use std::time::Duration;

use gizai_cloud_client::Error as CloudError;
use gizai_cloud_client::workspaces::{Claim, ClaimHolder};
use gizai_core::cloud_claims::{self, Held, Listed, SharedCard};
use gizai_core::{cloud_copy, cloud_share, ids};
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::runs::Note;

/// How often the claim of a live run is renewed (HC-d's lease is 30 minutes; research 3.3: every 5 minutes).
pub const RENEW_EVERY: Duration = Duration::from_secs(5 * 60);

/// The refusals, word for word.
pub const NOT_SHARED_CARD: &str = "This card isn't in a shared project.";

/// The contract's `CardClaim`: whose a shared card's claim is, as this computer knows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardClaim {
    pub task_id: String,
    pub member_id: String,
    pub member_name: String,
    pub device_name: String,
    pub expires_at: i64,
    pub is_yours: bool,
}

/// "Taken by Ana on PC" ("Taken by you on PC" for your own member on another computer).
pub fn taken_by(name: &str, device: &str) -> String {
    format!("Taken by {name} on {device}")
}

/// Why a Take didn't go: Hersir Cloud can't be reached, or this computer is signed out.
pub fn take_offline(identifier: &str) -> String {
    format!("Hersir Cloud can't be reached, so {identifier} isn't taken: a shared card is taken only with Hersir Cloud's claim. Try again once you're online.")
}

/// Why a run of a shared card doesn't start offline (3.3: no claim offline).
pub fn start_offline(identifier: &str) -> String {
    format!("{identifier} doesn't start: Hersir Cloud can't be reached, and a shared card starts only once Hersir Cloud gives this computer its claim.")
}

/// Why a run of a shared card this computer didn't take doesn't start.
pub fn take_first(identifier: &str) -> String {
    format!("{identifier} is a shared card this computer hasn't taken: take it first (Take), so only this computer runs it.")
}

/// What a run whose claim lapsed while offline says (3.3).
pub fn lapsed(identifier: &str, name: &str) -> String {
    format!("Your run on {identifier} went on while you were offline, but {name} took the card. Its branch is kept.")
}

fn core(e: gizai_core::Error) -> String {
    match e {
        gizai_core::Error::Invalid(m) => m,
        e => e.to_string(),
    }
}

/// `claims-changed`, for the card (None: several).
pub fn changed(st: &AppState, task_id: Option<&str>) {
    (st.notify)(Note::ClaimsChanged(task_id.map(str::to_string)));
}

/// The shared card `task_id` (its id or identifier), or "This card isn't in a shared project."
fn card(st: &AppState, task_id: &str) -> Result<SharedCard, String> {
    cloud_claims::shared_card(&st.db, task_id).map_err(core)?.ok_or_else(|| NOT_SHARED_CARD.to_string())
}

/// Your member id in the workspace, as it was opened here.
fn you_in(st: &AppState, ws: &str) -> Option<String> {
    cloud_share::open_workspaces(&st.db).ok()?.into_iter().find(|w| w.id == ws).map(|w| w.member_id).filter(|m| !m.is_empty())
}

/// A member's name here (their actor's), "you" for your own member id.
fn name_of(st: &AppState, ws: &str, member_id: &str) -> String {
    if you_in(st, ws).as_deref() == Some(member_id) {
        return "you".into();
    }
    actor_name(st, member_id).unwrap_or_else(|| "someone".into())
}

fn actor_name(st: &AppState, actor_id: &str) -> Option<String> {
    st.db.read(|c| {
        use rusqlite::OptionalExtension;
        Ok(c.query_row("SELECT name FROM actors WHERE id = ?1", [actor_id], |r| r.get::<_, String>(0)).optional()?)
    }).ok().flatten().filter(|n| !n.trim().is_empty())
}

/// What is known as the contract's `CardClaim`.
fn as_card_claim(st: &AppState, h: &Held) -> CardClaim {
    CardClaim {
        task_id: h.task_id.clone(),
        member_id: h.member_id.clone(),
        member_name: actor_name(st, &h.member_id).unwrap_or_else(|| if h.yours { crate::runs::actor_name(st, &st.you_id) } else { "Someone".into() }),
        device_name: h.device_name.clone(),
        expires_at: h.expires_at,
        is_yours: h.yours,
    }
}

/// Hersir Cloud couldn't be reached (or answered with a server error): the call may work later.
fn offline(e: &CloudError) -> bool {
    matches!(e, CloudError::Network(_) | CloudError::SlowDown { .. }) || e.status().is_some_and(|s| s >= 500)
}

/// This computer's claim of the card, as Hersir Cloud gave it, kept here; the run it names stays unless `run_id` names one.
fn keep_yours(st: &AppState, c: &SharedCard, expires_at: i64, run_id: Option<&str>) -> Result<Held, String> {
    let before = cloud_claims::of(&st.db, &c.task_id).map_err(core)?.filter(|h| h.yours);
    let held = Held {
        task_id: c.task_id.clone(),
        workspace_id: c.workspace_id.clone(),
        member_id: you_in(st, &c.workspace_id).unwrap_or_default(),
        device_name: crate::cloud::computer_name(st),
        expires_at,
        yours: true,
        run_id: run_id.map(str::to_string).or(before.and_then(|b| b.run_id)),
        released: false,
    };
    cloud_claims::put(&st.db, held.clone()).map_err(core)?;
    Ok(held)
}

/// Another computer holds the card: kept here, so this computer's agents, Chief and Coordinator leave it. Its line.
fn keep_theirs(st: &AppState, c: &SharedCard, h: &ClaimHolder) -> String {
    let held = Held {
        task_id: c.task_id.clone(),
        workspace_id: c.workspace_id.clone(),
        member_id: h.member_id.clone(),
        device_name: h.device_name.clone(),
        expires_at: if h.expires_at > 0 { h.expires_at } else { ids::now_ms() + cloud_claims::LEASE_MS },
        yours: false,
        run_id: None,
        released: false,
    };
    if let Err(e) = cloud_claims::put(&st.db, held) {
        eprintln!("hersir: keeping another computer's claim of a shared card failed: {e}");
    }
    changed(st, Some(&c.task_id));
    taken_by(&name_of(st, &c.workspace_id, &h.member_id), &h.device_name)
}

/// The agents may start on the card now (it was taken here).
fn wake(st: &AppState, task_id: &str) {
    let (st, id) = (st.clone(), task_id.to_string());
    tauri::async_runtime::spawn(async move { crate::runs::dispatch(&st, &id).await; });
}

// ---- the rules in the prompts ----

/// HT-140: the rule line of a Coordinator's prompt (its chat and its board check) for a project shared with a workspace;
/// empty for one that isn't.
pub fn coordinator_rule(st: &AppState, project: &gizai_core::model::Project, you: &str) -> String {
    match cloud_share::shared_with(&st.db, &project.id) {
        Ok(Some(_)) => format!("- {key} is shared with a workspace, so other members work its cards on their own computers. Act only on {key}'s \
            cards this computer took (Take) or that were made here for {you} (a card you make is assigned to {you}); read the others and \
            leave them: Hersir refuses the rest.\n", key = project.key),
        _ => String::new(),
    }
}

/// HT-140: the rule line of the Chief's heartbeat when a project here is shared with a workspace; empty when none is.
pub fn chief_rule(st: &AppState, you: &str) -> String {
    match cloud_share::shared_projects(&st.db) {
        Ok(list) if !list.is_empty() => format!("- A project shared with a workspace has cards other members work on their own computers. Act only \
            on its cards this computer took (Take) or that were made here for {you}; read the others and leave them: Hersir refuses the rest.\n"),
        _ => String::new(),
    }
}

// ---- the commands' work ----

/// Whose the card's claim is, as known here: yours, another computer's (until its lease ends), or None (also for a card of a
/// project that isn't shared).
pub fn card_claim(st: &AppState, task_id: &str) -> Result<Option<CardClaim>, String> {
    let Some(c) = cloud_claims::shared_card(&st.db, task_id).map_err(core)? else { return Ok(None) };
    let now = ids::now_ms();
    Ok(cloud_claims::of(&st.db, &c.task_id).map_err(core)?
        .filter(|h| h.yours || (!h.released && h.expires_at > now))
        .map(|h| as_card_claim(st, &h)))
}

/// **Take**: this computer claims the card on Hersir Cloud, and its agents may run it. Another computer's claim: "Taken by
/// Ana on PC", and this computer's agents leave the card. Offline or signed out: not taken.
pub fn take(st: &AppState, task_id: &str) -> Result<CardClaim, String> {
    let c = card(st, task_id)?;
    let Ok(signed) = crate::cloud::signed(st) else { return Err(take_offline(&c.identifier)) };
    // a run of this computer already going names itself
    let run = cloud_claims::of(&st.db, &c.task_id).map_err(core)?.filter(|h| h.yours).and_then(|h| h.run_id);
    match signed.api.claim(&c.workspace_id, &c.task_id, run.as_deref(), st.db.device_id()) {
        Ok(Claim::Yours { expires_at }) => {
            let held = keep_yours(st, &c, expires_at, None)?;
            changed(st, Some(&c.task_id));
            wake(st, &c.task_id);
            Ok(as_card_claim(st, &held))
        }
        Ok(Claim::Claimed(h)) => Err(keep_theirs(st, &c, &h)),
        Err(e) if gizai_cloud_client::workspaces::is(&e, "not_member") => {
            crate::workspaces::removed(st, &c.workspace_id);
            Err(crate::workspaces::NOT_A_MEMBER.into())
        }
        Err(e) if offline(&e) => Err(take_offline(&c.identifier)),
        Err(e) => Err(crate::workspaces::refused(st, e)),
    }
}

/// **Release**: this computer lets the card go (`DELETE …/claims/{task_id}`), and its agents leave it until it is taken
/// again. Refused while a run of it goes here. Offline, it is let go here all the same: its lease runs out on Hersir Cloud.
pub fn release(st: &AppState, task_id: &str) -> Result<(), String> {
    let c = card(st, task_id)?;
    if crate::runs::live_run_on(st, &c.task_id).is_some() {
        return Err(format!("{} has a run going on this computer: stop it first.", c.identifier));
    }
    let mut theirs = None;
    if let Ok(signed) = crate::cloud::signed(st) {
        match signed.api.release_claim(&c.workspace_id, &c.task_id) {
            Ok(holder) => theirs = holder,
            Err(e) if gizai_cloud_client::workspaces::is(&e, "not_member") => {
                crate::workspaces::removed(st, &c.workspace_id);
                return Ok(());
            }
            Err(e) if offline(&e) || matches!(e, CloudError::NotFound { .. }) => {}
            Err(e) => return Err(crate::workspaces::refused(st, e)),
        }
    }
    match theirs {
        Some(h) => {
            keep_theirs(st, &c, &h);
        }
        None => {
            let held = Held {
                task_id: c.task_id.clone(), workspace_id: c.workspace_id.clone(), member_id: you_in(st, &c.workspace_id).unwrap_or_default(),
                device_name: crate::cloud::computer_name(st), expires_at: ids::now_ms(), yours: false, run_id: None, released: true,
            };
            cloud_claims::put(&st.db, held).map_err(core)?;
            changed(st, Some(&c.task_id));
        }
    }
    Ok(())
}

// ---- runs ----

/// Before a run of the card starts (its worktree not made yet): None for a card of a project that isn't shared. A shared
/// card starts only when it is this computer's (taken here, or made here for you) and Hersir Cloud gives the claim now:
/// else why not ("Taken by Ana on PC", take it first, or offline).
pub fn before_run(st: &AppState, task_id: &str) -> Result<Option<SharedCard>, String> {
    let Some(c) = cloud_claims::shared_card(&st.db, task_id).map_err(core)? else { return Ok(None) };
    if !cloud_claims::mine(&st.db, &c.task_id).map_err(core)? {
        let now = ids::now_ms();
        return Err(match cloud_claims::of(&st.db, &c.task_id).map_err(core)? {
            Some(h) if !h.yours && !h.released && h.expires_at > now => taken_by(&name_of(st, &c.workspace_id, &h.member_id), &h.device_name),
            _ => take_first(&c.identifier),
        });
    }
    let Ok(signed) = crate::cloud::signed(st) else { return Err(start_offline(&c.identifier)) };
    // HT-186: a claim that still names an ended run (its release couldn't go) is let go first: Hersir Cloud refuses the
    // same computer another run while it holds (`409 claimed`)
    if let Some(h) = cloud_claims::of(&st.db, &c.task_id).map_err(core)?.filter(|h| h.yours)
        && h.run_id.as_deref().is_some_and(|r| !crate::runs::is_live(st, r))
    {
        release_run(st, &h);
    }
    match signed.api.claim(&c.workspace_id, &c.task_id, None, st.db.device_id()) {
        Ok(Claim::Yours { expires_at }) => {
            keep_yours(st, &c, expires_at, None)?;
            changed(st, Some(&c.task_id));
            Ok(Some(c))
        }
        Ok(Claim::Claimed(h)) => Err(keep_theirs(st, &c, &h)),
        Err(e) if gizai_cloud_client::workspaces::is(&e, "not_member") => {
            crate::workspaces::removed(st, &c.workspace_id);
            Err(crate::workspaces::NOT_A_MEMBER.into())
        }
        Err(e) if offline(&e) => Err(start_offline(&c.identifier)),
        Err(e) => Err(crate::workspaces::refused(st, e)),
    }
}

/// The run `run_id` of the shared card is recorded: its claim names it (`POST …/claims` again, which renews it). Offline, the
/// run goes on and its claim names it here, for the renewal and the release.
pub fn run_started(st: &AppState, c: &SharedCard, run_id: &str) {
    let answer = crate::cloud::signed(st).map_err(|_| None).and_then(|s| s.api.claim(&c.workspace_id, &c.task_id, Some(run_id), st.db.device_id()).map_err(Some));
    let expires_at = match answer {
        Ok(Claim::Yours { expires_at }) => expires_at,
        Ok(Claim::Claimed(h)) => {
            lost(st, c, run_id, &h);
            return;
        }
        Err(_) => cloud_claims::of(&st.db, &c.task_id).ok().flatten().map(|h| h.expires_at).unwrap_or_else(ids::now_ms),
    };
    if let Err(e) = keep_yours(st, c, expires_at, Some(run_id)) {
        eprintln!("hersir: keeping the claim of a shared card's run failed: {e}");
    }
}

/// The run `run_id` of the card ended: its claim is released (`DELETE …/claims/{task_id}`), and the card stays taken here for
/// its next run. Offline, the release is tried again on the next renewal. Another computer holds the card now: the claim had
/// lapsed while offline, and the run says so.
pub fn run_ended(st: &AppState, task_id: &str, run_id: &str) {
    let Ok(Some(h)) = cloud_claims::of(&st.db, task_id) else { return };
    if !h.yours || h.run_id.as_deref() != Some(run_id) {
        return;
    }
    release_run(st, &h);
}

/// Releases the claim of an ended run `h.run_id` (see `run_ended`).
fn release_run(st: &AppState, h: &Held) {
    let Some(run_id) = h.run_id.clone() else { return };
    let Ok(Some(c)) = cloud_claims::shared_card(&st.db, &h.task_id) else {
        let _ = cloud_claims::forget(&st.db, &h.task_id);
        return;
    };
    let Ok(signed) = crate::cloud::signed(st) else { return };
    match signed.api.release_claim(&c.workspace_id, &c.task_id) {
        Ok(None) => {}
        Ok(Some(holder)) => {
            lost(st, &c, &run_id, &holder);
            return;
        }
        Err(e) if matches!(e, CloudError::NotFound { .. }) => {}
        Err(e) if gizai_cloud_client::workspaces::is(&e, "not_member") => {
            crate::workspaces::removed(st, &c.workspace_id);
            return;
        }
        Err(e) => {
            eprintln!("hersir: releasing a shared card's claim failed, so it is tried again later: {e}");
            return;
        }
    }
    let done = cloud_claims::edit(&st.db, |m| {
        if let Some(x) = m.get_mut(&h.task_id).filter(|x| x.yours && x.run_id.as_deref() == Some(run_id.as_str())) {
            x.run_id = None;
            x.expires_at = ids::now_ms();
        }
    });
    if let Err(e) = done {
        eprintln!("hersir: keeping a released claim failed: {e}");
    }
    changed(st, Some(&h.task_id));
}

/// This computer's claim of the card lapsed while it was offline, and another computer holds it now (3.3): the run stops if
/// it still goes (its worktree and branch stay), says so, and the card is that computer's from now on.
fn lost(st: &AppState, c: &SharedCard, run_id: &str, h: &ClaimHolder) {
    let name = name_of(st, &c.workspace_id, &h.member_id);
    let line = lapsed(&c.identifier, &name);
    if crate::runs::is_live(st, run_id) {
        crate::runs::stop(st, run_id);
    }
    crate::runs::note_run(st, run_id, &line);
    eprintln!("hersir: {line}");
    keep_theirs(st, c, h);
}

/// Renews the claim of each live run of a shared card here, and releases those of runs that ended (the sender's thread,
/// every `RENEW_EVERY`, after a reconnect, and for the cards of `only` after a `claim.changed`). Offline: the runs go on.
pub fn renew_due(st: &AppState, only: Option<&[String]>) {
    let Ok(yours) = cloud_claims::yours(&st.db) else { return };
    let Ok(signed) = crate::cloud::signed(st) else { return };
    for h in yours.into_iter().filter(|h| only.is_none_or(|o| o.contains(&h.task_id))) {
        let Some(run_id) = h.run_id.clone() else { continue };
        if !crate::runs::is_live(st, &run_id) {
            release_run(st, &h);
            continue;
        }
        let Ok(Some(c)) = cloud_claims::shared_card(&st.db, &h.task_id) else { continue };
        // one that lapsed is renewed too, or taken anew for this run, while nobody else took the card
        match signed.api.renew_claim(&c.workspace_id, &c.task_id, &run_id, st.db.device_id()) {
            Ok(Claim::Yours { expires_at }) => {
                let _ = cloud_claims::edit(&st.db, |m| {
                    if let Some(x) = m.get_mut(&c.task_id).filter(|x| x.yours) {
                        x.expires_at = expires_at;
                    }
                });
            }
            Ok(Claim::Claimed(holder)) => lost(st, &c, &run_id, &holder),
            Err(e) if gizai_cloud_client::workspaces::is(&e, "not_member") => crate::workspaces::removed(st, &c.workspace_id),
            Err(e) => eprintln!("hersir: renewing a shared card's claim failed, so its run goes on: {e}"),
        }
    }
    if let Ok(n) = cloud_claims::tidy(&st.db)
        && n > 0
    {
        changed(st, None);
    }
}

/// `claim.changed { task_id }` on the workspace `ws`'s channel: one this computer holds is checked by the sender at once
/// (its renewal); and the sender reads the workspace's claims at once (HT-170, `read_due`), so another computer's Take,
/// release or lapse of the card shows here.
pub fn claim_changed(st: &AppState, ws: &str, task_id: &str) {
    if let Ok(Some(h)) = cloud_claims::of(&st.db, task_id)
        && h.yours
    {
        crate::workspaces::claims_due(st, task_id);
    }
    crate::workspaces::claims_read_due(st, ws, Some(task_id));
}

/// HT-170: reads Hersir Cloud's claims of the workspace `ws` (`GET /workspaces/{ws}/claims`) and keeps another computer's
/// claim of each card here, in place of what was known (`cloud_claims::keep_listed`; `only`: just these cards, as a
/// `claim.changed` names them): its Take shows here ("Taken by Ben on Laptop") without a Take here, and its release or
/// lapse clears it. `claims-changed` for the cards whose holder moved. Signed out or offline: the error, nothing changes.
pub fn read(st: &AppState, ws: &str, only: Option<&[String]>) -> Result<(), String> {
    let signed = crate::cloud::signed(st)?;
    let listed = match signed.api.claims(ws) {
        Ok(l) => l,
        Err(e) if gizai_cloud_client::workspaces::is(&e, "not_member") => {
            crate::workspaces::removed(st, ws);
            return Ok(());
        }
        Err(e) => return Err(crate::workspaces::refused(st, e)),
    };
    let listed: Vec<Listed> = listed.into_iter()
        .map(|c| Listed { task_id: c.task_id, member_id: c.member_id, device_name: c.device_name, expires_at: c.expires_at })
        .collect();
    let you = you_in(st, ws);
    let moved = cloud_claims::keep_listed(&st.db, ws, you.as_deref(), &crate::cloud::computer_name(st), &listed, only).map_err(core)?;
    match moved.as_slice() {
        [] => {}
        [one] => changed(st, Some(one)),
        _ => changed(st, None),
    }
    Ok(())
}

/// HT-170: the sender's reads of the workspaces' claims (`read`): every workspace open here (`open`) when `all` (at start,
/// after a reconnect, on the renew clock), and each workspace of `due`: all its cards (None: its channel joined again) or
/// the cards a `claim.changed` named. When the list can't be read after a `claim.changed`, another computer's claim of
/// those cards known here is forgotten, as it may have gone.
pub fn read_due(st: &AppState, open: &[String], all: bool, due: Vec<(String, Option<String>)>) {
    let mut by_ws: BTreeMap<String, Option<Vec<String>>> = BTreeMap::new();
    if all {
        for ws in open {
            by_ws.insert(ws.clone(), None);
        }
    }
    for (ws, task) in due {
        if !open.contains(&ws) {
            continue;
        }
        let entry = by_ws.entry(ws).or_insert_with(|| Some(Vec::new()));
        match task {
            None => *entry = None,
            Some(t) => {
                if let Some(list) = entry
                    && !list.contains(&t)
                {
                    list.push(t);
                }
            }
        }
    }
    for (ws, only) in by_ws {
        let Err(e) = read(st, &ws, only.as_deref()) else { continue };
        eprintln!("hersir: reading a workspace's claims failed: {e}");
        let Some(cards) = only else { continue };
        let mut gone: Vec<String> = Vec::new();
        let done = cloud_claims::edit(&st.db, |m| {
            m.retain(|id, h| {
                let forget = cards.contains(id) && !h.yours && !h.released;
                if forget {
                    gone.push(id.clone());
                }
                !forget
            });
        });
        match (done, gone.as_slice()) {
            (Err(e), _) => eprintln!("hersir: forgetting another computer's claim failed: {e}"),
            (Ok(()), []) => {}
            (Ok(()), [one]) => changed(st, Some(one)),
            (Ok(()), _) => changed(st, None),
        }
    }
}

/// Hersir Cloud took this computer's changes `sent` (tbl, row id, op, columns as they went) in the workspace `ws`: a card
/// assigned here to you is taken at once; one of yours assigned here to another member is let go.
pub fn after_sent(st: &AppState, ws: &str, sent: &[(String, String, String, Option<serde_json::Value>)]) {
    let you = cloud_copy::you_ids(&st.db, &st.you_id);
    let others: Vec<String> = cloud_copy::members(&st.db, ws).unwrap_or_default().into_iter().filter(|m| !m.is_you).map(|m| m.actor_id).collect();
    for (tbl, row_id, op, cols) in sent {
        if tbl != "tasks" || op == "delete" {
            continue;
        }
        let Some(assignee) = cols.as_ref().and_then(|c| c.get("assignee_actor_id")) else { continue };
        let assignee = assignee.as_str().unwrap_or_default();
        if !assignee.is_empty() && you.iter().any(|y| y == assignee) {
            if let Err(e) = take(st, row_id) {
                eprintln!("hersir: taking a card you assigned to yourself failed: {e}");
            }
        } else if others.iter().any(|o| o == assignee)
            && cloud_claims::taken_here(&st.db, row_id).unwrap_or(false)
            && crate::runs::live_run_on(st, row_id).is_none()
            && let Err(e) = release(st, row_id)
        {
            eprintln!("hersir: letting go of a card assigned to another member failed: {e}");
        }
    }
}
