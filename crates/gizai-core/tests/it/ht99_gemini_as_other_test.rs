//! HT-99 QA, in core: a CLI saved as Gemini, a kind Hersir no longer has, keeps running as Other.
//! - `clis::list` and `clis::get` read it as kind `other`, with its id, name, command, environment lines and `shell`, and
//!   without arguments of its own `-p {prompt} --output-format text -m {model}`; arguments of its own stay. Reading writes
//!   nothing: the setting keeps `gemini` until the list is saved again.
//! - Saving the list with it works, and writes it as Other with those arguments and its id.
//! - An agent, the agents' Defaults line and a card's pick on it keep their CLI, and the card's run resolves to it.
//! - A team template that names the kind `gemini` imports onto the first Other CLI; with none set up, its note names Other,
//!   not Gemini.
use gizai_core::clis::{self, Cli};
use gizai_core::db::Db;
use gizai_core::model::{AgentInput, ProjectInput, TaskInput};
use gizai_core::runs_on::{self, Defaults, RunsOn};
use gizai_core::templates::{self, Source};
use gizai_core::{projects, seed, settings, tasks, team};
use serde_json::{Value, json};

const AS_TEXT: &str = "-p {prompt} --output-format text -m {model}";

/// The `clis` setting as an older Hersir saved it: a Gemini entry without arguments, and one typed through the shell with
/// arguments of its own.
fn saved_by_an_older_hersir() -> Value {
    json!([
        {"id": "g1", "name": "Gemini", "kind": "gemini", "command": "/usr/bin/gemini",
         "env": ["GEMINI_API_KEY=abc", "HOME_DIR=~/.gem"], "args": "", "shell": false},
        {"id": "g2", "name": "Gemini work", "kind": "gemini", "command": "gemini-work",
         "env": [], "args": "-p {prompt} --yolo", "shell": true},
    ])
}

fn with_old_entries() -> (Db, seed::SeedIds) {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    settings::set(&db, "clis", &saved_by_an_older_hersir()).unwrap();
    (db, s)
}

fn raw(db: &Db) -> Value {
    settings::get::<Value>(db, "clis").unwrap().unwrap()
}

#[test]
fn the_text_arguments_are_the_cards_word_for_word() {
    assert_eq!(clis::GEMINI_AS_OTHER, AS_TEXT);
    // HT-101: an Other that speaks ACP is a kind of its own; HT-103: OpenCode too; gemini stays gone
    assert_eq!(clis::KINDS, ["claude_code", "codex", "other", "acp", "opencode", "grok", "antigravity", "muse"],
               "HT-104: Grok Build is a kind; HT-107: Antigravity too; HT-105: Muse Code too");
}

#[test]
fn a_cli_saved_as_gemini_lists_as_other_with_its_id_and_the_arguments_to_run_as_text() {
    let (db, _) = with_old_entries();
    let all = clis::list(&db).unwrap();
    assert_eq!(all.iter().map(|c| (c.id.as_str(), c.kind.as_str())).collect::<Vec<_>>(),
               [("claude_code", "claude_code"), ("g1", "other"), ("g2", "other")]);
    assert_eq!(all[1], Cli {
        id: "g1".into(), name: "Gemini".into(), kind: "other".into(), command: "/usr/bin/gemini".into(),
        env: vec!["GEMINI_API_KEY=abc".into(), "HOME_DIR=~/.gem".into()], args: AS_TEXT.into(), shell: false, claude_setup: false,
    });
    assert_eq!(all[2], Cli {
        id: "g2".into(), name: "Gemini work".into(), kind: "other".into(), command: "gemini-work".into(),
        env: vec![], args: "-p {prompt} --yolo".into(), shell: true, claude_setup: false,
    }, "arguments of its own and shell stay");
    assert_eq!(clis::get(&db, "g1").unwrap(), all[1]);
    assert_eq!(clis::get(&db, " g2 ").unwrap().kind, "other");
    assert!(clis::efforts(&all[1].kind).is_empty(), "Other takes no effort level");

    // Reading wrote nothing: the setting keeps what the older Hersir saved.
    assert_eq!(raw(&db), saved_by_an_older_hersir());
}

#[test]
fn saving_the_list_with_an_entry_saved_as_gemini_works_and_writes_it_as_other() {
    // As Settings sends it back: the list as read, without the built-in Claude Code.
    let (db, _) = with_old_entries();
    let shown: Vec<Cli> = clis::list(&db).unwrap().into_iter().filter(|c| c.id != clis::CLAUDE_CODE).collect();
    let saved = clis::save(&db, shown).unwrap();
    assert_eq!(saved.iter().map(|c| (c.id.as_str(), c.kind.as_str(), c.args.as_str())).collect::<Vec<_>>(),
               [("claude_code", "claude_code", ""), ("g1", "other", AS_TEXT), ("g2", "other", "-p {prompt} --yolo")]);
    let stored = raw(&db);
    assert_eq!(stored.as_array().unwrap().iter().map(|c| c["kind"].as_str().unwrap()).collect::<Vec<_>>(), ["other", "other"]);
    assert_eq!((stored[0]["id"].as_str(), stored[0]["args"].as_str(), stored[0]["env"].clone()),
               (Some("g1"), Some(AS_TEXT), json!(["GEMINI_API_KEY=abc", "HOME_DIR=~/.gem"])));

    // As it is in the setting: kind gemini, saved again as it is.
    let (db, _) = with_old_entries();
    let as_stored: Vec<Cli> = serde_json::from_value(saved_by_an_older_hersir()).unwrap();
    let saved = clis::save(&db, as_stored).unwrap();
    assert_eq!(saved.iter().map(|c| (c.id.as_str(), c.kind.as_str())).collect::<Vec<_>>(),
               [("claude_code", "claude_code"), ("g1", "other"), ("g2", "other")]);
    clis::check(&saved).unwrap();

    // A new entry can't pick the kind: the list's own refusal names the three kinds.
    let e = clis::save(&db, vec![Cli { name: "X".into(), kind: "cursor".into(), command: "cursor-agent".into(), ..Default::default() }])
        .unwrap_err().to_string();
    assert!(e.contains("a CLI is Claude Code, Codex or Other, not cursor"), "{e}");
}

#[test]
fn an_agent_the_agents_line_and_a_cards_pick_on_it_keep_their_cli() {
    let (db, s) = with_old_entries();
    let agent = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput {
        name: "Gemini Agent".into(), role_key: "backend".into(), adapter: "g1".into(), model: Some("gemini-2.5-pro".into()),
        ..Default::default()
    }).unwrap();
    assert_eq!(team::agent(&db, &agent).unwrap().adapter.as_deref(), Some("g1"));
    let effort = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput {
        name: "Effort".into(), role_key: "backend".into(), adapter: "g1".into(), effort: Some("high".into()), ..Default::default()
    });
    assert!(effort.is_err(), "Other takes no effort level: {effort:?}");

    let d = runs_on::set_defaults(&db, &s.you_id, Defaults {
        agents: RunsOn { cli: "g2".into(), model: None, effort: None }, ..Default::default()
    }).unwrap();
    assert_eq!(d.agents.cli, "g2");
    assert_eq!(runs_on::defaults(&db).unwrap().agents.cli, "g2");

    let ht = projects::create(&db, &s.you_id, ProjectInput { name: "Hersir trimmed".into(), key: "HT".into(), ..Default::default() }).unwrap();
    let card = tasks::create(&db, &s.you_id, TaskInput {
        project_id: ht, title: "Export invoices".into(), assignee_id: Some(agent.clone()), ..Default::default()
    }).unwrap();
    let pick = RunsOn { cli: "g1".into(), model: Some("gemini-2.5-flash".into()), effort: None };
    runs_on::set_card(&db, &s.you_id, &card, Some(pick.clone())).unwrap();
    assert_eq!(runs_on::card(&db, &card).unwrap(), Some(pick), "the pick is kept: its CLI is still in the list");
    let r = runs_on::resolve(&db, &card, Some(&agent)).unwrap();
    assert_eq!((r.cli.as_str(), r.model.as_deref(), r.from.as_str()), ("g1", Some("gemini-2.5-flash"), runs_on::FROM_CARD));

    // Saving the list again (as Other) keeps all three.
    let shown: Vec<Cli> = clis::list(&db).unwrap().into_iter().filter(|c| c.id != clis::CLAUDE_CODE).collect();
    clis::save(&db, shown).unwrap();
    assert_eq!(team::agent(&db, &agent).unwrap().adapter.as_deref(), Some("g1"));
    assert_eq!(runs_on::defaults(&db).unwrap().agents.cli, "g2");
    assert_eq!(runs_on::resolve(&db, &card, Some(&agent)).unwrap().cli, "g1");
}

/// The first team, exported, with one agent without Chat on the kind `gemini`, as an older Hersir's file has it.
fn template_naming_gemini(db: &Db, team_id: &str) -> (templates::TemplateFile, String) {
    let mut f = templates::export(db, team_id).unwrap();
    let a = f.agents.iter_mut().find(|a| !a.chat).expect("an agent without Chat");
    a.cli = "gemini".into();
    a.effort = Some("high".into());
    a.model = Some("gemini-2.5-pro".into());
    let name = a.name.clone();
    (f, name)
}

#[test]
fn a_template_that_names_gemini_imports_onto_the_other_cli() {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed_with_agents(&db, "Jeffrey", || None).unwrap();
    settings::set(&db, "clis", &saved_by_an_older_hersir()).unwrap();
    let (f, name) = template_naming_gemini(&db, &s.team_id);
    let source = Source { json: Some(serde_json::to_string(&f).unwrap()), ..Default::default() };

    let plan = templates::preview(&db, &source).unwrap();
    let a = plan.agents.iter().find(|a| a.file_name == name).unwrap();
    assert_eq!((a.cli_name.as_str(), a.model.as_deref(), a.effort.as_deref()), ("Gemini", Some("gemini-2.5-pro"), None),
               "on the first Other CLI (the entry saved as Gemini), with no effort");
    assert!(plan.notes.iter().all(|n| !n.contains("Gemini CLI")), "{:?}", plan.notes);

    let t = team::get(&db, &templates::import(&db, &s.you_id, &source, "Copied team").unwrap()).unwrap();
    let on_it: Vec<_> = t.members.iter().filter(|m| m.adapter.as_deref() == Some("g1")).collect();
    assert_eq!(on_it.len(), 1, "one agent on it");
    assert_eq!((on_it[0].model.as_deref(), on_it[0].effort.as_deref()), (Some("gemini-2.5-pro"), None));
}

#[test]
fn a_template_that_names_gemini_without_an_other_cli_runs_on_claude_code_and_its_note_names_other() {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed_with_agents(&db, "Jeffrey", || None).unwrap();
    let (f, name) = template_naming_gemini(&db, &s.team_id);
    let source = Source { json: Some(serde_json::to_string(&f).unwrap()), ..Default::default() };
    let plan = templates::preview(&db, &source).unwrap();
    let a = plan.agents.iter().find(|a| a.file_name == name).unwrap();
    assert_eq!(a.cli_name, "Claude Code");
    assert!(plan.notes.iter().any(|n| n.starts_with("No Other CLI is set up: ")), "{:?}", plan.notes);
    assert!(plan.notes.iter().all(|n| !n.contains("Gemini")), "{:?}", plan.notes);
}
