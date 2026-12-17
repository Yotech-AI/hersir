//! HT-23 QA, in core: another model for one request (`runs_on::PICKS`, `Pick`, `picks_of`, `with_picks`, `check_picks`,
//! `tasks::create_picked`).
//! - The picks the text box sends are checked before anything is saved: a project by its key (any case) or its id, a line
//!   one `set_card` takes. An unknown project, a CLI that isn't in Settings → Coding CLIs, or an effort the CLI doesn't take
//!   is refused, naming the project. A project picked twice keeps the last pick.
//! - A message's meta carries them under `runs_on_picks`, by project id, beside what the meta had; a message without them
//!   has none, and a meta without picks is left as it is.
//! - A card made with a pick (`create_picked`) has it from the start (`runs_on::card`, `resolve` from "card", ahead of the
//!   agent's own line, so QA's run uses it too); one made without a pick has none. A pick its CLI can't take refuses the
//!   card, and then no card is made.
use std::collections::HashMap;

use gizai_core::clis::{self, Cli};
use gizai_core::db::Db;
use gizai_core::model::*;
use gizai_core::runs_on::{self, Pick, RunsOn};
use gizai_core::{projects, seed, tasks, team};
use serde_json::{Value, json};

fn line(cli: &str, model: Option<&str>, effort: Option<&str>) -> RunsOn {
    RunsOn { cli: cli.into(), model: model.map(str::to_string), effort: effort.map(str::to_string) }
}

fn pick(project: &str, l: &RunsOn) -> Pick {
    Pick { project: project.into(), runs_on: l.clone() }
}

struct W {
    db: Db,
    you: String,
    team: String,
    codex: String,
    /// Project SITE ("website") and WEB ("shop").
    site: String,
    web: String,
}

fn setup() -> W {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let saved = clis::save(&db, vec![Cli { name: "Codex".into(), kind: "codex".into(), command: "codex".into(), ..Default::default() }]).unwrap();
    let codex = saved.iter().find(|c| c.name == "Codex").unwrap().id.clone();
    let site = projects::create(&db, &s.you_id, ProjectInput { name: "website".into(), key: "SITE".into(), ..Default::default() }).unwrap();
    let web = projects::create(&db, &s.you_id, ProjectInput { name: "shop".into(), key: "WEB".into(), ..Default::default() }).unwrap();
    W { db, you: s.you_id, team: s.team_id, codex, site, web }
}

impl W {
    fn input(&self, project: &str, title: &str, assignee: Option<&str>) -> TaskInput {
        TaskInput { project_id: project.into(), title: title.into(), assignee_id: assignee.map(str::to_string), ..Default::default() }
    }
    fn count(&self, project: &str) -> usize {
        tasks::list(&self.db, &TaskFilter { project_id: Some(project.into()), ..Default::default() }).unwrap().len()
    }
}

// ---- the picks are checked before anything is saved ----

#[test]
fn a_pick_names_its_project_by_key_in_any_case_or_by_id_and_comes_back_by_project_id_tidied() {
    let w = setup();
    let opus = line("claude_code", Some("opus"), Some("high"));
    let codex = line(&w.codex, Some("gpt-5-codex"), Some("minimal"));
    let got = runs_on::check_picks(&w.db, vec![pick("site", &opus), pick(&w.web, &codex)]).unwrap();
    assert_eq!(got, HashMap::from([(w.site.clone(), opus.clone()), (w.web.clone(), codex.clone())]));
    // tidied as set_card saves it: an empty CLI is the built-in Claude Code, the effort in lower case, an empty model none
    let got = runs_on::check_picks(&w.db, vec![pick(" SITE ", &line("", Some(" "), Some("HIGH")))]).unwrap();
    assert_eq!(got, HashMap::from([(w.site.clone(), line("claude_code", None, Some("high")))]));
    // none sent: none, and nothing is read
    assert!(runs_on::check_picks(&w.db, vec![]).unwrap().is_empty());
    // a project picked twice keeps the last
    let got = runs_on::check_picks(&w.db, vec![pick("SITE", &opus), pick(&w.site, &codex)]).unwrap();
    assert_eq!(got, HashMap::from([(w.site.clone(), codex)]));
}

#[test]
fn a_pick_for_an_unknown_project_or_one_its_cli_cant_take_is_refused_naming_the_project() {
    let w = setup();
    let ok = line("claude_code", Some("opus"), Some("high"));
    let e = runs_on::check_picks(&w.db, vec![pick("SITE", &ok), pick("NOPE", &ok)]).unwrap_err().to_string();
    assert_eq!(e, "not found: project NOPE");
    let e = runs_on::check_picks(&w.db, vec![pick("SITE", &line("gone-cli", Some("opus"), None))]).unwrap_err().to_string();
    assert!(e.starts_with("SITE: there is no coding CLI with id gone-cli"), "{e}");
    let e = runs_on::check_picks(&w.db, vec![pick("SITE", &line("claude_code", Some("opus"), Some("banana")))]).unwrap_err().to_string();
    assert!(e.starts_with("SITE: effort is ") && e.ends_with("not banana"), "{e}");
    // Codex's efforts aren't Claude Code's (HT-102: they run to max and ultra now)
    let e = runs_on::check_picks(&w.db, vec![pick("WEB", &line(&w.codex, None, Some("banana")))]).unwrap_err().to_string();
    assert!(e.starts_with("WEB: effort is minimal, ") && e.ends_with("not banana"), "{e}");
    assert!(runs_on::check_picks(&w.db, vec![pick("WEB", &line(&w.codex, None, Some("ultra")))]).is_ok());
    // a card's run may be on a CLI that can't run the chat: Codex is fine for a project's cards
    assert!(runs_on::check_picks(&w.db, vec![pick("WEB", &line(&w.codex, Some("gpt-5"), None))]).is_ok());
}

// ---- in a message's meta ----

#[test]
fn a_messages_meta_carries_the_picks_by_project_id_beside_what_it_had_and_a_meta_without_picks_stays_as_it_is() {
    let w = setup();
    let opus = line("claude_code", Some("opus"), Some("high"));
    let picks = HashMap::from([(w.site.clone(), opus.clone())]);
    // beside an answer's meta (HT-7's answers_item)
    let meta = runs_on::with_picks(Some(json!({"answers": "item-1"})), &picks).unwrap();
    assert_eq!(meta, json!({"answers": "item-1", "runs_on_picks": {(w.site.clone()): {"cli": "claude_code", "model": "opus", "effort": "high"}}}));
    assert_eq!(runs_on::PICKS, "runs_on_picks");
    assert_eq!(runs_on::picks_of(Some(&meta)), picks);
    // no meta before: one with only the picks
    assert_eq!(runs_on::with_picks(None, &picks), Some(json!({"runs_on_picks": {(w.site.clone()): {"cli": "claude_code", "model": "opus", "effort": "high"}}})));
    // no picks: the meta as it was, None too
    assert_eq!(runs_on::with_picks(Some(json!({"answers": "item-1"})), &HashMap::new()), Some(json!({"answers": "item-1"})));
    assert_eq!(runs_on::with_picks(None, &HashMap::new()), None);
    // a message without picks has none
    assert!(runs_on::picks_of(None).is_empty());
    assert!(runs_on::picks_of(Some(&json!({"answers": "item-1"}))).is_empty());
    assert!(runs_on::picks_of(Some(&json!({"runs_on_picks": "not an object"}))).is_empty());
    // a line that can't be read is left out, the others stay (tidied)
    let mixed = json!({"runs_on_picks": {"p1": {"cli": "", "model": "opus", "effort": "HIGH"}, "p2": 42}});
    assert_eq!(runs_on::picks_of(Some(&mixed)), HashMap::from([("p1".to_string(), line("claude_code", Some("opus"), Some("high")))]));
    // a Pick as the text box sends it (camelCase)
    let sent: Pick = serde_json::from_value(json!({"project": "SITE", "runsOn": {"cli": "claude_code", "model": "opus", "effort": "high"}})).unwrap();
    assert_eq!(sent, pick("SITE", &opus));
    let back: Value = serde_json::to_value(&sent).unwrap();
    assert_eq!(back, json!({"project": "SITE", "runsOn": {"cli": "claude_code", "model": "opus", "effort": "high"}}));
}

// ---- a card made with a pick ----

#[test]
fn a_card_made_with_a_pick_has_it_from_the_start_and_every_run_of_it_uses_it_qas_too() {
    let w = setup();
    // QA with a model of its own, which a card's own pick beats
    let qa = team::add_agent(&w.db, &w.you, &w.team, AgentInput { name: "QA Agent".into(), role_key: "qa".into(),
        model: Some("sonnet".into()), effort: Some("low".into()), ..Default::default() }).unwrap();
    let opus = line("claude_code", Some("opus"), Some("high"));
    let picked = tasks::create_picked(&w.db, &w.you, w.input(&w.site, "Pricing page with three plans", Some(&qa)), None, &[], Some(opus.clone())).unwrap();
    assert_eq!(runs_on::card(&w.db, &picked).unwrap(), Some(opus.clone()));
    let r = runs_on::resolve(&w.db, &picked, Some(&qa)).unwrap();
    assert_eq!((r.line(), r.from.as_str()), (opus.clone(), "card"), "QA's run uses the card's pick");
    assert_eq!(tasks::get(&w.db, &picked).unwrap().identifier, "SITE-1");
    // a card made without one has none: QA's own line
    let plain = tasks::create_picked(&w.db, &w.you, w.input(&w.web, "Checkout", Some(&qa)), None, &[], None).unwrap();
    assert_eq!(runs_on::card(&w.db, &plain).unwrap(), None);
    assert_eq!(runs_on::resolve(&w.db, &plain, Some(&qa)).unwrap().from, "agent");
    // create_with is create_picked without a pick
    let with = tasks::create_with(&w.db, &w.you, w.input(&w.site, "About page", None), None, &[]).unwrap();
    assert_eq!(runs_on::card(&w.db, &with).unwrap(), None);
}

#[test]
fn a_pick_its_cli_cant_take_refuses_the_card_and_no_card_is_made() {
    let w = setup();
    let before = w.count(&w.site);
    let e = tasks::create_picked(&w.db, &w.you, w.input(&w.site, "Pricing page", None), None, &[],
                                 Some(line("claude_code", Some("opus"), Some("banana")))).unwrap_err().to_string();
    assert!(e.contains("effort is ") && e.ends_with("not banana"), "{e}");
    assert_eq!(w.count(&w.site), before, "the write is undone: no card without its pick");
    let e = tasks::create_picked(&w.db, &w.you, w.input(&w.site, "Pricing page", None), None, &[],
                                 Some(line("gone-cli", None, None))).unwrap_err().to_string();
    assert!(e.contains("there is no coding CLI with id gone-cli"), "{e}");
    assert_eq!(w.count(&w.site), before);
}
