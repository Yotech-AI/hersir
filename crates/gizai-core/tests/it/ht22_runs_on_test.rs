//! HT-22 QA, in core: Settings → Defaults (`runs_on`).
//! - A card's run uses, in this order (A10): the card's own pick, the agent's own line, the project's line, the agents'
//!   default; each of the four wins in its turn (`resolve`, the app's `resolveRunsOn(cardId)`).
//! - Changing the agents' line changes the next run of an agent on "Default", not of one with its own model; changing the
//!   Coordinators' line changes the next turn of a Coordinator on "Default", not of one with its own model.
//! - The upgrade (migration 0032's hook) fills the three lines from what the agents ran on and puts on Default only those
//!   whose own line is the same: after it every agent, the Chief and the Coordinators run on what they ran on before.
//! - New agents start on Default; saving another Runs on, model or effort takes one off it. The lines refuse what can't run
//!   (an unknown CLI, a wrong effort, the Chief or the Coordinators off Claude Code); "Answer on another account" moves the
//!   Chief's line; a CLI a line or a project runs on can't be removed.
use std::path::Path;

use gizai_core::clis::{self, Cli};
use gizai_core::db::{self, Db};
use gizai_core::model::*;
use gizai_core::runs_on::{self, Defaults, Resolved, RunsOn};
use gizai_core::{coordinator, projects, runs, seed, settings, tasks, team};
use rusqlite::Connection;

fn line(cli: &str, model: Option<&str>, effort: Option<&str>) -> RunsOn {
    RunsOn { cli: cli.into(), model: model.map(str::to_string), effort: effort.map(str::to_string) }
}

fn resolved(l: &RunsOn, from: &str) -> Resolved {
    Resolved { cli: l.cli.clone(), model: l.model.clone(), effort: l.effort.clone(), from: from.into() }
}

struct W {
    db: Db,
    you: String,
    team: String,
    /// Settings → Coding CLIs: Codex, a second Claude Code account ("Claude 2") and an Other CLI ("Crush", which can't run
    /// the chat).
    codex: String,
    claude2: String,
    crush: String,
    /// Project HT, with its Coordinator.
    ht: String,
}

fn setup() -> W {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let saved = clis::save(&db, vec![
        Cli { name: "Codex".into(), kind: "codex".into(), command: "codex".into(), ..Default::default() },
        Cli { name: "Claude 2".into(), kind: "claude_code".into(), command: "claude".into(), env: vec!["CLAUDE_CONFIG_DIR=~/.claude-2".into()], ..Default::default() },
        Cli { name: "Crush".into(), kind: "other".into(), command: "crush".into(), ..Default::default() },
    ]).unwrap();
    let id = |n: &str| saved.iter().find(|c| c.name == n).unwrap().id.clone();
    let ht = projects::create(&db, &s.you_id, ProjectInput { name: "Hersir trimmed".into(), key: "HT".into(), ..Default::default() }).unwrap();
    W { codex: id("Codex"), claude2: id("Claude 2"), crush: id("Crush"), db, you: s.you_id, team: s.team_id, ht }
}

impl W {
    fn agent(&self, name: &str, input: AgentInput) -> String {
        team::add_agent(&self.db, &self.you, &self.team, AgentInput { name: name.into(), role_key: "backend".into(), ..input }).unwrap()
    }
    /// A card of `project` for `agent` (its assignee: the agent Run starts).
    fn card(&self, project: &str, agent: Option<&str>) -> String {
        tasks::create(&self.db, &self.you, TaskInput { project_id: project.into(), title: "Export invoices".into(),
                                                       assignee_id: agent.map(str::to_string), ..Default::default() }).unwrap()
    }
    fn defaults(&self, d: Defaults) {
        runs_on::set_defaults(&self.db, &self.you, d).unwrap();
    }
    /// The CLI and model a run records (`runs.adapter`, `runs.model`).
    fn run_line(&self, run: &str) -> (String, Option<String>) {
        self.db.read(|c| Ok(c.query_row("SELECT adapter, model FROM runs WHERE id=?1", [run], |r| Ok((r.get(0)?, r.get(1)?)))?)).unwrap()
    }
    /// The next card run of `agent` on `card`, as `runs::create` records it.
    fn next_run(&self, agent: &str, card: &str) -> (String, Option<String>) {
        let r = runs::create(&self.db, agent, card, "backend", "S", "/tmp", "/tmp", "hersir/x", "/tmp/r.jsonl").unwrap();
        let on = self.run_line(&r);
        // a card has one run at a time: this one ends before the next starts
        runs::finish(&self.db, &r, "succeeded", None, 0, 0, 0, None).unwrap();
        on
    }
    fn member(&self, id: &str) -> team::Member {
        team::agent(&self.db, id).unwrap()
    }
}

// ---- A10: each of the four levels wins in its turn ----

#[test]
fn the_agents_default_wins_for_an_agent_on_default_a_card_without_a_pick_and_a_project_without_a_line() {
    let w = setup();
    let agents = line(&w.codex, Some("gpt-5-codex"), Some("high"));
    w.defaults(Defaults { agents: agents.clone(), ..Default::default() });
    let be = w.agent("Backend Agent", AgentInput::default());
    assert!(w.member(&be).runs_on_default, "a new agent that names no line starts on Default");
    let card = w.card(&w.ht, Some(&be));
    assert_eq!(runs_on::resolve(&w.db, &card, None).unwrap(), resolved(&agents, "default"));
    assert_eq!(runs_on::resolve(&w.db, &card, Some(&be)).unwrap(), resolved(&agents, "default"));
    // a card nobody would run yet: the agents' default too
    let nobody = w.card(&w.ht, None);
    assert_eq!(runs_on::resolve(&w.db, &nobody, None).unwrap(), resolved(&agents, "default"));
}

#[test]
fn the_projects_line_wins_over_the_agents_default_for_an_agent_on_default() {
    let w = setup();
    w.defaults(Defaults { agents: line(&w.codex, Some("gpt-5-codex"), Some("high")), ..Default::default() });
    let ht_line = line(&w.claude2, Some("opus"), Some("max"));
    assert_eq!(runs_on::set_project(&w.db, &w.you, &w.ht, Some(ht_line.clone())).unwrap(), Some(ht_line.clone()));
    assert_eq!(runs_on::project(&w.db, &w.ht).unwrap(), Some(ht_line.clone()));
    assert_eq!(projects::get(&w.db, &w.ht).unwrap().runs_on, Some(ht_line.clone()), "the project row carries it");
    let be = w.agent("Backend Agent", AgentInput::default());
    let card = w.card(&w.ht, Some(&be));
    assert_eq!(runs_on::resolve(&w.db, &card, None).unwrap(), resolved(&ht_line, "project"));
    let nobody = w.card(&w.ht, None);
    assert_eq!(runs_on::resolve(&w.db, &nobody, None).unwrap(), resolved(&ht_line, "project"), "with no agent: the project's line");
    // another project without a line of its own follows the agents' default
    let ga = projects::create(&w.db, &w.you, ProjectInput { name: "Gizai".into(), key: "GA".into(), ..Default::default() }).unwrap();
    let ga_card = w.card(&ga, Some(&be));
    assert_eq!(runs_on::resolve(&w.db, &ga_card, None).unwrap().from, "default");
    // None puts HT back on Default
    assert_eq!(runs_on::set_project(&w.db, &w.you, &w.ht, None).unwrap(), None);
    assert_eq!(runs_on::resolve(&w.db, &card, None).unwrap().from, "default");
}

#[test]
fn the_agents_own_line_wins_over_the_projects_line_and_the_agents_default() {
    let w = setup();
    w.defaults(Defaults { agents: line(&w.codex, Some("gpt-5-codex"), Some("high")), ..Default::default() });
    runs_on::set_project(&w.db, &w.you, &w.ht, Some(line(&w.claude2, Some("opus"), Some("max")))).unwrap();
    let qa = w.agent("QA Agent", AgentInput { model: Some("sonnet".into()), effort: Some("low".into()), ..Default::default() });
    assert!(!w.member(&qa).runs_on_default, "a new agent given a model of its own isn't on Default");
    let card = w.card(&w.ht, Some(&qa));
    assert_eq!(runs_on::resolve(&w.db, &card, None).unwrap(), resolved(&line("claude_code", Some("sonnet"), Some("low")), "agent"));
}

#[test]
fn the_cards_own_pick_wins_over_everything() {
    let w = setup();
    w.defaults(Defaults { agents: line(&w.codex, Some("gpt-5-codex"), Some("high")), ..Default::default() });
    runs_on::set_project(&w.db, &w.you, &w.ht, Some(line(&w.claude2, Some("opus"), Some("max")))).unwrap();
    let qa = w.agent("QA Agent", AgentInput { model: Some("sonnet".into()), ..Default::default() });
    let card = w.card(&w.ht, Some(&qa));
    let pick = line(&w.codex, Some("gpt-5"), Some("minimal"));
    assert_eq!(runs_on::set_card(&w.db, &w.you, &card, Some(pick.clone())).unwrap(), Some(pick.clone()));
    assert_eq!(runs_on::card(&w.db, &card).unwrap(), Some(pick.clone()));
    assert_eq!(runs_on::resolve(&w.db, &card, None).unwrap(), resolved(&pick, "card"));
    assert_eq!(runs_on::resolve(&w.db, &card, Some(&qa)).unwrap(), resolved(&pick, "card"));
    assert_eq!(w.next_run(&qa, &card), (w.codex.clone(), Some("gpt-5".into())), "the run records the card's pick");
    // without the pick the agent's own line again
    runs_on::set_card(&w.db, &w.you, &card, None).unwrap();
    assert_eq!(runs_on::resolve(&w.db, &card, None).unwrap().from, "agent");
}

// ---- the agents' line and the Coordinators' line ----

#[test]
fn changing_the_agents_default_changes_the_next_run_of_an_agent_on_default_and_not_of_one_with_its_own_model() {
    let w = setup();
    let on_default = w.agent("Backend Agent", AgentInput::default());
    let own = w.agent("QA Agent", AgentInput { model: Some("sonnet".into()), ..Default::default() });
    let (c1, c2) = (w.card(&w.ht, Some(&on_default)), w.card(&w.ht, Some(&own)));
    assert_eq!(w.next_run(&on_default, &c1), ("claude_code".to_string(), None), "the built-in Claude Code before anything was picked");
    assert_eq!(w.next_run(&own, &c2), ("claude_code".to_string(), Some("sonnet".into())));

    w.defaults(Defaults { agents: line(&w.codex, Some("gpt-5-codex"), Some("high")), ..Default::default() });
    assert_eq!(w.next_run(&on_default, &c1), (w.codex.clone(), Some("gpt-5-codex".into())), "the next run is on the new line");
    assert_eq!(runs_on::resolve(&w.db, &c1, None).unwrap().effort.as_deref(), Some("high"));
    assert_eq!(w.next_run(&own, &c2), ("claude_code".to_string(), Some("sonnet".into())), "its own model stays");
    assert_eq!(runs_on::resolve(&w.db, &c2, None).unwrap().from, "agent");

    w.defaults(Defaults { agents: line(&w.claude2, Some("opus"), Some("max")), ..Default::default() });
    assert_eq!(w.next_run(&on_default, &c1), (w.claude2.clone(), Some("opus".into())));
    assert_eq!(w.next_run(&own, &c2), ("claude_code".to_string(), Some("sonnet".into())));
    // the agent's settings as saved don't change: Default only changes what its runs start on
    let m = w.member(&on_default);
    assert_eq!((m.adapter.as_deref(), m.model.as_deref(), m.runs_on_default), (Some("claude_code"), None, true));
    let e = runs_on::effective(&w.db, m).unwrap();
    assert_eq!((e.adapter.as_deref(), e.model.as_deref(), e.effort.as_deref()), (Some(w.claude2.as_str()), Some("opus"), Some("max")));
}

#[test]
fn changing_the_coordinators_line_changes_the_next_turn_of_a_coordinator_on_default_and_not_of_one_with_its_own_model() {
    let w = setup();
    let ga = projects::create(&w.db, &w.you, ProjectInput { name: "Gizai".into(), key: "GA".into(), ..Default::default() }).unwrap();
    let ht_c = coordinator::ensure(&w.db, &w.you, &w.ht).unwrap().expect("HT's Coordinator");
    let ga_c = coordinator::ensure(&w.db, &w.you, &ga).unwrap().expect("GA's Coordinator");
    assert!(w.member(&ht_c).runs_on_default && w.member(&ga_c).runs_on_default, "every Coordinator starts on Default");
    // GA's Coordinator gets a model of its own in its form (no choice of Default given): off Default
    let m = w.member(&ga_c);
    team::update_agent(&w.db, &w.you, &ga_c, AgentInput { name: m.name.clone(), role_key: m.role_key.clone(), adapter: m.adapter.clone().unwrap_or_default(),
        model: Some("sonnet".into()), effort: m.effort.clone(), ..Default::default() }).unwrap();
    assert!(!w.member(&ga_c).runs_on_default);
    let (ht_t, ga_t) = (coordinator::thread(&w.db, &w.you, &w.ht).unwrap(), coordinator::thread(&w.db, &w.you, &ga).unwrap());
    let turn = |agent: &str, thread: &str| w.run_line(&runs::create_chat(&w.db, agent, thread, "S", "/tmp", "/tmp/t.jsonl").unwrap());

    let coords = line(&w.claude2, Some("opus"), Some("high"));
    w.defaults(Defaults { coordinators: coords.clone(), ..Default::default() });
    assert_eq!(turn(&ht_c, &ht_t), (w.claude2.clone(), Some("opus".into())), "HT's next turn is on the Coordinators' line");
    let e = runs_on::effective(&w.db, w.member(&ht_c)).unwrap();
    assert_eq!((e.adapter.as_deref(), e.model.as_deref(), e.effort.as_deref()), (Some(w.claude2.as_str()), Some("opus"), Some("high")));
    assert_eq!(turn(&ga_c, &ga_t), ("claude_code".to_string(), Some("sonnet".into())), "GA's keeps its own model");

    w.defaults(Defaults { coordinators: line("claude_code", Some("haiku"), Some("low")), ..Default::default() });
    assert_eq!(turn(&ht_c, &ht_t), ("claude_code".to_string(), Some("haiku".into())));
    assert_eq!(runs_on::effective(&w.db, w.member(&ht_c)).unwrap().effort.as_deref(), Some("low"));
    assert_eq!(turn(&ga_c, &ga_t), ("claude_code".to_string(), Some("sonnet".into())));
    // a project's own line or the agents' line doesn't move a Coordinator on Default
    runs_on::set_project(&w.db, &w.you, &w.ht, Some(line(&w.codex, Some("gpt-5-codex"), None))).unwrap();
    w.defaults(Defaults { coordinators: line("claude_code", Some("haiku"), Some("low")), agents: line(&w.codex, None, None), ..Default::default() });
    assert_eq!(turn(&ht_c, &ht_t), ("claude_code".to_string(), Some("haiku".into())));
}

#[test]
fn the_chief_on_default_follows_the_chief_line_only() {
    let w = setup();
    let chief = w.agent("Chief", AgentInput { role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() });
    assert!(w.member(&chief).runs_on_default);
    let chief_line = line(&w.claude2, Some("opus"), Some("xhigh"));
    w.defaults(Defaults { chief: chief_line.clone(), coordinators: line("claude_code", Some("haiku"), None), agents: line(&w.codex, None, None) });
    assert_eq!(runs_on::chief(&w.db).unwrap(), resolved(&chief_line, "default"));
    let (thread, _) = gizai_core::chat::main_thread(&w.db, &w.you, &chief).unwrap();
    let r = runs::create_chat(&w.db, &chief, &thread, "S", "/tmp", "/tmp/t.jsonl").unwrap();
    assert_eq!(w.run_line(&r), (w.claude2.clone(), Some("opus".into())));
}

// ---- what new agents start on, and saving one ----

#[test]
fn a_new_agent_starts_on_default_and_saving_another_line_without_a_choice_takes_it_off_default() {
    let w = setup();
    let be = w.agent("Backend Agent", AgentInput::default());
    let m = w.member(&be);
    assert!(m.runs_on_default);
    let input = AgentInput { name: m.name.clone(), role_key: m.role_key.clone(), adapter: m.adapter.clone().unwrap_or_default(), ..Default::default() };
    // the same line saved again keeps it on Default
    team::update_agent(&w.db, &w.you, &be, input.clone()).unwrap();
    assert!(w.member(&be).runs_on_default, "nothing changed: still on Default");
    // another effort, no choice given: its own line
    team::update_agent(&w.db, &w.you, &be, AgentInput { effort: Some("high".into()), ..input.clone() }).unwrap();
    assert!(!w.member(&be).runs_on_default, "another effort is its own line");
    // the choice Default given: on Default again, and its own line kept for later
    team::update_agent(&w.db, &w.you, &be, AgentInput { effort: Some("high".into()), runs_on_default: Some(true), ..input.clone() }).unwrap();
    let m = w.member(&be);
    assert!(m.runs_on_default);
    assert_eq!(m.effort.as_deref(), Some("high"), "its own line stays, unread");
    // a Runs on of its own at creation: not on Default; the choice Default at creation: on Default
    let cx = w.agent("Codex Agent", AgentInput { adapter: w.codex.clone(), ..Default::default() });
    assert!(!w.member(&cx).runs_on_default);
    let d = w.agent("Default Agent", AgentInput { model: Some("opus".into()), runs_on_default: Some(true), ..Default::default() });
    assert!(w.member(&d).runs_on_default);
}

// ---- what the lines refuse ----

#[test]
fn the_lines_refuse_an_unknown_cli_a_wrong_effort_and_the_chief_or_the_coordinators_on_a_cli_that_cant_chat() {
    let w = setup();
    let bad = |d: Defaults| runs_on::set_defaults(&w.db, &w.you, d).unwrap_err().to_string();
    let e = bad(Defaults { agents: line("nope", None, None), ..Default::default() });
    assert!(e.contains("Agents: there is no coding CLI with id nope"), "{e}");
    // HT-102: Codex runs the chat, an Other CLI doesn't
    let e = bad(Defaults { chief: line(&w.crush, None, None), ..Default::default() });
    assert!(e.starts_with("The Chief: ") && e.contains("Crush"), "{e}");
    let e = bad(Defaults { coordinators: line(&w.crush, None, None), ..Default::default() });
    assert!(e.starts_with("Coordinators: ") && e.contains("Crush"), "{e}");
    let e = bad(Defaults { agents: line(&w.codex, None, Some("banana")), ..Default::default() });
    assert!(e.contains("Agents: effort is minimal, low, medium, high, xhigh, max, ultra, not banana"), "{e}");
    let e = bad(Defaults { agents: line("claude_code", None, Some("minimal")), ..Default::default() });
    assert!(e.starts_with("Agents: effort is ") && e.ends_with("not minimal"), "{e}");
    assert_eq!(runs_on::defaults(&w.db).unwrap(), Defaults::default(), "nothing saved");
    // the agents may run on Codex; the Chief and the Coordinators on a second Claude Code account
    let ok = Defaults { chief: line(&w.claude2, Some("opus"), Some("HIGH ")), coordinators: line(&w.claude2, None, None),
                        agents: line(&w.codex, Some(" gpt-5-codex "), Some("xhigh")) };
    let saved = runs_on::set_defaults(&w.db, &w.you, ok).unwrap();
    assert_eq!(saved.chief, line(&w.claude2, Some("opus"), Some("high")), "tidied");
    assert_eq!(saved.agents, line(&w.codex, Some("gpt-5-codex"), Some("xhigh")));
    assert_eq!(runs_on::defaults(&w.db).unwrap(), saved);
    // HT-102: the Chief and the Coordinators on Codex, with an effort of Codex's
    let on_codex = Defaults { chief: line(&w.codex, None, Some("max")), coordinators: line(&w.codex, None, None), agents: line(&w.codex, None, None) };
    let saved = runs_on::set_defaults(&w.db, &w.you, on_codex.clone()).unwrap();
    assert_eq!(saved, on_codex);
    // a project's line: the same checks, named by its key
    let e = runs_on::set_project(&w.db, &w.you, &w.ht, Some(line("nope", None, None))).unwrap_err().to_string();
    assert!(e.starts_with("HT: there is no coding CLI with id nope"), "{e}");
    assert!(runs_on::set_project(&w.db, &w.you, "no-such-project", None).is_err());
    assert_eq!(runs_on::project(&w.db, &w.ht).unwrap(), None);
}

#[test]
fn a_cli_a_line_or_a_project_runs_on_cant_be_removed() {
    let w = setup();
    w.defaults(Defaults { agents: line(&w.codex, None, None), ..Default::default() });
    let only_claude2 = clis::list(&w.db).unwrap().into_iter().filter(|c| c.id == w.claude2).collect::<Vec<_>>();
    let e = clis::save(&w.db, only_claude2.clone()).unwrap_err().to_string();
    assert!(e.contains("Settings → Defaults has Agents on Codex"), "{e}");
    w.defaults(Defaults::default());
    runs_on::set_project(&w.db, &w.you, &w.ht, Some(line(&w.codex, None, None))).unwrap();
    let e = clis::save(&w.db, only_claude2.clone()).unwrap_err().to_string();
    assert!(e.contains("Settings → Defaults has HT on Codex"), "{e}");
    runs_on::set_project(&w.db, &w.you, &w.ht, None).unwrap();
    clis::save(&w.db, only_claude2).unwrap();
    assert!(clis::list(&w.db).unwrap().iter().all(|c| c.id != w.codex), "nothing runs on Codex now: it goes");
}

#[test]
fn answer_on_another_account_moves_the_chiefs_line_or_its_own_runs_on() {
    let w = setup();
    let chief = w.agent("Chief", AgentInput { role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() });
    w.defaults(Defaults { chief: line("claude_code", Some("opus"), Some("high")), ..Default::default() });
    let r = runs_on::chief_moves_to(&w.db, &w.you, &w.claude2).unwrap();
    assert_eq!(r, resolved(&line(&w.claude2, Some("opus"), Some("high")), "default"), "model and effort stay");
    assert_eq!(runs_on::defaults(&w.db).unwrap().chief.cli, w.claude2);
    assert!(runs_on::chief_moves_to(&w.db, &w.you, &w.crush).is_err(), "an Other CLI can't run the chat");
    assert_eq!(runs_on::defaults(&w.db).unwrap().chief.cli, w.claude2, "unchanged");
    // HT-102: Codex can
    runs_on::chief_moves_to(&w.db, &w.you, &w.codex).unwrap();
    assert_eq!(runs_on::defaults(&w.db).unwrap().chief.cli, w.codex);
    runs_on::chief_moves_to(&w.db, &w.you, &w.claude2).unwrap();
    // the Chief on a line of its own: its own Runs on moves, the chief line stays
    let m = w.member(&chief);
    team::update_agent(&w.db, &w.you, &chief, AgentInput { name: m.name.clone(), role_key: m.role_key.clone(), adapter: "claude_code".into(),
        model: Some("sonnet".into()), chat_enabled: Some(true), runs_on_default: Some(false), ..Default::default() }).unwrap();
    let r = runs_on::chief_moves_to(&w.db, &w.you, &w.claude2).unwrap();
    assert_eq!(r, resolved(&line(&w.claude2, Some("sonnet"), None), "agent"));
    assert_eq!(w.member(&chief).adapter.as_deref(), Some(w.claude2.as_str()));
    runs_on::chief_moves_to(&w.db, &w.you, "claude_code").unwrap();
    assert_eq!(runs_on::defaults(&w.db).unwrap().chief.cli, w.claude2, "the chief line didn't move");
}

#[test]
fn a_new_install_puts_its_agents_on_default_with_the_lines_they_run_on() {
    let db = Db::open_in_memory().unwrap();
    seed::ensure_seed_with_agents(&db, "Sanne", || Some(Cli { name: "Codex".into(), kind: "codex".into(), command: "codex".into(), ..Default::default() })).unwrap();
    let codex = clis::list(&db).unwrap().into_iter().find(|c| c.kind == "codex").unwrap().id;
    let d = runs_on::defaults(&db).unwrap();
    // HT-102: Codex runs the chat too, so all three lines start on it
    assert_eq!((d.chief.cli.as_str(), d.coordinators.cli.as_str(), d.agents.cli.as_str()), (codex.as_str(), codex.as_str(), codex.as_str()));
    let all = team::all_agents(&db).unwrap();
    let agents: Vec<_> = all.iter().map(|(_, m)| m).filter(|m| m.kind == "agent" && m.coordinator_of.is_none()).collect();
    assert!(!agents.is_empty() && agents.iter().all(|m| m.runs_on_default), "every agent of a new install is on Default");
    for m in &agents {
        let l = runs_on::agent_line(&db, m, None).unwrap();
        // HT-102: the Chief on Codex too, the others where the seed put them
        assert_eq!(l.cli, codex, "{}", m.name);
        assert_eq!(m.adapter.as_deref(), Some(codex.as_str()), "{}", m.name);
    }
}

// ---- the upgrade: everyone runs on what it ran on before ----

/// Undoes HT-136's 0034 and HT-22's 0032 on the file at `path`: none of its columns, no setting, schema 31 (what the Hersir before it left).
fn back_to_31(path: &Path) {
    let c = Connection::open(path).unwrap();
    c.execute_batch("ALTER TABLE projects DROP COLUMN site_icon; ALTER TABLE projects DROP COLUMN site_json; ALTER TABLE projects DROP COLUMN website_url; DROP TABLE run_summaries; DROP TABLE cloud_audit_heads; DROP TABLE cloud_outbox; DROP TABLE cloud_members; DROP TABLE cloud_projects; DROP TABLE cloud_workspaces; ALTER TABLE agent_configs DROP COLUMN runs_on_default; ALTER TABLE tasks DROP COLUMN runs_on_json;
        ALTER TABLE projects DROP COLUMN runs_on_json; DELETE FROM settings WHERE key = 'runs_on_defaults'; PRAGMA user_version = 31;").unwrap();
}

fn set_line(path: &Path, agent: &str, l: &RunsOn) {
    let c = Connection::open(path).unwrap();
    c.execute("UPDATE agent_configs SET adapter=?2, model=?3, effort=?4 WHERE actor_id=?1", rusqlite::params![agent, l.cli, l.model, l.effort]).unwrap();
}

#[test]
fn after_the_upgrade_the_chief_the_coordinators_and_the_agents_run_on_what_they_ran_on_before() {
    assert_eq!(db::SCHEMA_VERSION, 35, "0032 is HT-22's");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gizai.db");
    let (w_ids, codex) = {
        let db = Db::open(&path).unwrap();
        let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
        let codex = clis::save(&db, vec![Cli { name: "Codex".into(), kind: "codex".into(), command: "codex".into(), ..Default::default() }]).unwrap()
            .into_iter().find(|c| c.kind == "codex").unwrap().id;
        let ht = projects::create(&db, &s.you_id, ProjectInput { name: "Hersir trimmed".into(), key: "HT".into(), ..Default::default() }).unwrap();
        let ga = projects::create(&db, &s.you_id, ProjectInput { name: "Gizai".into(), key: "GA".into(), ..Default::default() }).unwrap();
        let add = |name: &str, role: &str, chat: bool| team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: name.into(), role_key: role.into(),
            chat_enabled: chat.then_some(true), ..Default::default() }).unwrap();
        // made in this order: the first made wins a tie
        let chief = add("Chief", "lead", true);
        let be = add("Backend Agent", "backend", false);
        let fe = add("Frontend Agent", "frontend", false);
        let qa = add("QA Agent", "qa", false);
        let ht_c = coordinator::ensure(&db, &s.you_id, &ht).unwrap().unwrap();
        let ga_c = coordinator::ensure(&db, &s.you_id, &ga).unwrap().unwrap();
        let card = tasks::create(&db, &s.you_id, TaskInput { project_id: ht.clone(), title: "Export".into(), assignee_id: Some(qa.clone()), ..Default::default() }).unwrap();
        ((s.you_id, chief, be, fe, qa, ht_c, ga_c, ht, card), codex)
    };
    let (_you, chief, be, fe, qa, ht_c, ga_c, ht, card) = w_ids;
    back_to_31(&path);
    // what each ran on before HT-22: its own Runs on, model and effort
    let chief_line = line("claude_code", Some("opus"), Some("high"));
    let board = line(&codex, Some("gpt-5-codex"), Some("high"));
    let before = [
        (chief.clone(), chief_line.clone()),
        (ht_c.clone(), chief_line.clone()),                              // made on the Chief's line (HT-44)
        (ga_c.clone(), line("claude_code", Some("sonnet"), Some("low"))), // changed since
        (be.clone(), board.clone()),
        (fe.clone(), board.clone()),
        (qa.clone(), line("claude_code", Some("sonnet"), None)),
    ];
    for (id, l) in &before {
        set_line(&path, id, l);
    }

    let db = Db::open(&path).unwrap();
    assert_eq!(db.read(|c| Ok(c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))?)).unwrap(), 35);
    let d = runs_on::defaults(&db).unwrap();
    assert_eq!(d, Defaults { chief: chief_line.clone(), coordinators: chief_line.clone(), agents: board.clone() },
               "the lines are what the Chief and most of the board's agents ran on");
    let on_default: Vec<(String, bool)> = before.iter().map(|(id, _)| (id.clone(), team::agent(&db, id).unwrap().runs_on_default)).collect();
    assert_eq!(on_default, vec![(chief.clone(), true), (ht_c.clone(), true), (ga_c.clone(), false), (be.clone(), true), (fe.clone(), true), (qa.clone(), false)],
               "on Default only those whose line is their default's");
    for (id, l) in &before {
        let m = team::agent(&db, id).unwrap();
        let now = runs_on::agent_line(&db, &m, None).unwrap();
        assert_eq!(now.line(), *l, "{} runs on what it ran on before", m.name);
        let e = runs_on::effective(&db, m.clone()).unwrap();
        assert_eq!((e.adapter.as_deref(), e.model.as_deref(), e.effort.as_deref()), (Some(l.cli.as_str()), l.model.as_deref(), l.effort.as_deref()), "{}", m.name);
    }
    assert_eq!(runs_on::chief(&db).unwrap().line(), chief_line);
    // a card's run too, the project without a line of its own (Default)
    assert_eq!(runs_on::project(&db, &ht).unwrap(), None);
    for (id, l) in before.iter().filter(|(id, _)| [&be, &fe, &qa].contains(&id)) {
        assert_eq!(runs_on::resolve(&db, &card, Some(id)).unwrap().line(), *l);
    }
    assert_eq!(runs_on::card(&db, &card).unwrap(), None, "no card has a pick of its own");
    // a second open changes nothing
    drop(db);
    let db = Db::open(&path).unwrap();
    assert_eq!(runs_on::defaults(&db).unwrap(), d);
    assert_eq!(settings::get::<serde_json::Value>(&db, runs_on::KEY).unwrap().unwrap()["agents"]["cli"], codex.as_str());
}

#[test]
fn the_upgrade_without_a_chief_or_agents_keeps_the_built_in_claude_code_and_a_tie_goes_to_the_first_made() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gizai.db");
    let (a, b) = {
        let db = Db::open(&path).unwrap();
        let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
        let a = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "A".into(), role_key: "backend".into(), ..Default::default() }).unwrap();
        let b = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "B".into(), role_key: "backend".into(), ..Default::default() }).unwrap();
        (a, b)
    };
    back_to_31(&path);
    set_line(&path, &a, &line("claude_code", Some("opus"), None));
    set_line(&path, &b, &line("claude_code", Some("sonnet"), None));
    let db = Db::open(&path).unwrap();
    let d = runs_on::defaults(&db).unwrap();
    assert_eq!((d.chief.clone(), d.coordinators.clone()), (RunsOn::builtin(), RunsOn::builtin()), "no Chief: the built-in Claude Code");
    assert_eq!(d.agents, line("claude_code", Some("opus"), None), "one each: the first made wins");
    assert!(team::agent(&db, &a).unwrap().runs_on_default && !team::agent(&db, &b).unwrap().runs_on_default);
    assert_eq!(runs_on::agent_line(&db, &team::agent(&db, &b).unwrap(), None).unwrap().model.as_deref(), Some("sonnet"));
}
