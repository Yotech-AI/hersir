//! HT-59 QA, in core: the Coordinators' pill under the chat's text box (`runs_on::coordinators`, `runs_on::set_coordinators`).
//! - `coordinators`: the line every Coordinator's next turn runs on, as `runs_on::thread` gives it for its conversation (its
//!   conversation's own Runs on with its line's model and effort, else its own line, else the coordinators line), or None when
//!   they differ; `counts` says how many run on each line, the line most run on first. With no Coordinator: the coordinators
//!   line and no counts. An archived project's Coordinator counts.
//! - `set_coordinators`, in one write: the coordinators line becomes the pick, every Coordinator goes on Default (also one with
//!   a line of its own, and an archived project's), and each Coordinator conversation's own Runs on is cleared, so every
//!   Coordinator's next turn runs on the pick. The chief line, the agents' line, the Chief and the main chat stay.
//! - It refuses what `set_chief` refuses, changing nothing: Codex and an Other CLI ("the chat runs on Claude Code only"), a CLI
//!   Hersir doesn't know, and an effort the CLI doesn't take.
//! - The pill follows a change made in Settings → Defaults or on a Coordinator's own form.
use gizai_core::clis::{self, Cli};
use gizai_core::db::Db;
use gizai_core::model::*;
use gizai_core::runs_on::{self, CoordinatorsLine, Defaults, LineCount, RunsOn};
use gizai_core::{chat, coordinator, projects, runs, seed, team};

fn line(cli: &str, model: Option<&str>, effort: Option<&str>) -> RunsOn {
    RunsOn { cli: cli.into(), model: model.map(str::to_string), effort: effort.map(str::to_string) }
}

fn count(l: &RunsOn, n: usize) -> LineCount {
    LineCount { line: l.clone(), n }
}

/// A project's Coordinator and its conversation.
struct Coord {
    id: String,
    thread: String,
    project: String,
}

struct W {
    db: Db,
    you: String,
    team: String,
    codex: String,
    opencode: String,
    claude2: String,
    chief: String,
    main: String,
    /// HT's, GA's and UN's Coordinators, made in that order.
    ht: Coord,
    ga: Coord,
    un: Coord,
}

const OPUS_MAX: (&str, &str) = ("opus", "max");

fn setup() -> W {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let saved = clis::save(&db, vec![
        Cli { name: "Codex".into(), kind: "codex".into(), command: "codex".into(), ..Default::default() },
        Cli { name: "OpenCode".into(), kind: "other".into(), command: "opencode".into(), ..Default::default() },
        Cli { name: "Claude 2".into(), kind: "claude_code".into(), command: "claude".into(), env: vec!["CLAUDE_CONFIG_DIR=~/.claude-2".into()], ..Default::default() },
    ]).unwrap();
    let id = |n: &str| saved.iter().find(|c| c.name == n).unwrap().id.clone();
    let chief = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    let (main, _) = chat::main_thread(&db, &s.you_id, &chief).unwrap();
    runs_on::set_defaults(&db, &s.you_id, Defaults { chief: line("claude_code", Some("opus"), Some("high")),
        coordinators: line("claude_code", Some(OPUS_MAX.0), Some(OPUS_MAX.1)), agents: line(&id("Codex"), Some("gpt-5-codex"), Some("high")) }).unwrap();
    let coord = |key: &str| {
        let p = projects::create(&db, &s.you_id, ProjectInput { name: format!("Project {key}"), key: key.into(), ..Default::default() }).unwrap();
        let c = coordinator::ensure(&db, &s.you_id, &p).unwrap().expect("its Coordinator");
        let t = coordinator::thread(&db, &s.you_id, &p).unwrap();
        Coord { id: c, thread: t, project: p }
    };
    let (ht, ga, un) = (coord("HT"), coord("GA"), coord("UN"));
    W { codex: id("Codex"), opencode: id("OpenCode"), claude2: id("Claude 2"), db, you: s.you_id, team: s.team_id, chief, main, ht, ga, un }
}

impl W {
    fn member(&self, id: &str) -> team::Member {
        team::agent(&self.db, id).unwrap()
    }
    fn coords(&self) -> [&Coord; 3] {
        [&self.ht, &self.ga, &self.un]
    }
    /// An agent on a line of its own (off Default), as its form saves it.
    fn own_line(&self, id: &str, cli: &str, model: &str, effort: &str) {
        let m = self.member(id);
        team::update_agent(&self.db, &self.you, id, AgentInput { name: m.name.clone(), role_key: m.role_key.clone(), adapter: cli.into(),
            model: Some(model.into()), effort: Some(effort.into()), chat_enabled: Some(m.chat_enabled), instructions_md: m.instructions_md.clone(),
            runs_on_default: Some(false), ..Default::default() }).unwrap();
        assert!(!self.member(id).runs_on_default);
    }
    fn thread_cli(&self, thread: &str) -> Option<String> {
        chat::get_thread(&self.db, thread).unwrap().cli
    }
    /// The CLI and model a Coordinator's next turn records (`runs.adapter`, `runs.model`), on its conversation's own Runs on
    /// when it has one, as the app starts it.
    fn next_turn(&self, c: &Coord) -> (String, Option<String>) {
        let own = self.thread_cli(&c.thread);
        let r = runs::create_chat_on(&self.db, &c.id, &c.thread, own.as_deref(), "S", "/tmp", "/tmp/t.jsonl").unwrap();
        let on = self.db.read(|x| Ok(x.query_row("SELECT adapter, model FROM runs WHERE id=?1", [&r], |r| Ok((r.get(0)?, r.get(1)?)))?)).unwrap();
        runs::finish(&self.db, &r, "succeeded", None, 0, 0, 0, None).unwrap();
        on
    }
    /// What `coordinators` gives must be what each Coordinator's conversation says its next turn runs on.
    fn agrees_with_threads(&self) -> CoordinatorsLine {
        let got = runs_on::coordinators(&self.db).unwrap();
        let lines: Vec<RunsOn> = self.coords().iter().map(|c| runs_on::thread(&self.db, &c.thread).unwrap()).collect();
        let total: usize = got.counts.iter().map(|x| x.n).sum();
        assert_eq!(total, lines.len(), "every Coordinator counted once: {got:?}");
        for x in &got.counts {
            assert_eq!(lines.iter().filter(|l| **l == x.line).count(), x.n, "{x:?} in {lines:?}");
        }
        got
    }
    fn archive(&self, project: &str) {
        let p = projects::get(&self.db, project).unwrap();
        projects::update(&self.db, &self.you, project, ProjectInput { name: p.name.clone(), key: p.key.clone(), status: Some("archived".into()),
            ..Default::default() }).unwrap();
        assert_eq!(projects::get(&self.db, project).unwrap().status, "archived");
    }
}

#[test]
fn coordinators_gives_the_line_every_coordinators_next_turn_runs_on_or_none_when_they_differ_with_how_many_on_each() {
    let w = setup();
    let opus_max = line("claude_code", Some("opus"), Some("max"));
    // every Coordinator on Default: the coordinators line, three on it
    assert_eq!(w.agrees_with_threads(), CoordinatorsLine { line: Some(opus_max.clone()), counts: vec![count(&opus_max, 3)] });

    // GA's Coordinator on a line of its own: mixed, the line most run on first
    w.own_line(&w.ga.id, "claude_code", "sonnet", "high");
    let sonnet_high = line("claude_code", Some("sonnet"), Some("high"));
    assert_eq!(w.agrees_with_threads(), CoordinatorsLine { line: None, counts: vec![count(&opus_max, 2), count(&sonnet_high, 1)] });

    // UN's conversation with its own Runs on (Answer on another account there): that CLI, with its line's model and effort
    chat::set_cli(&w.db, &w.you, &w.un.thread, Some(&w.claude2)).unwrap();
    let un_line = line(&w.claude2, Some("opus"), Some("max"));
    assert_eq!(runs_on::thread(&w.db, &w.un.thread).unwrap(), un_line);
    // three lines, one each: the first Coordinator's first
    assert_eq!(w.agrees_with_threads(), CoordinatorsLine { line: None,
        counts: vec![count(&opus_max, 1), count(&sonnet_high, 1), count(&un_line, 1)] });

    // the same line on another way counts as that line: GA's own line the coordinators line again
    w.own_line(&w.ga.id, "claude_code", "opus", "max");
    assert_eq!(w.agrees_with_threads(), CoordinatorsLine { line: None, counts: vec![count(&opus_max, 2), count(&un_line, 1)] });

    // an archived project's Coordinator still counts (a pick puts it on Default too)
    w.archive(&w.un.project);
    assert_eq!(runs_on::coordinators(&w.db).unwrap().counts, vec![count(&opus_max, 2), count(&un_line, 1)]);
}

#[test]
fn with_no_coordinator_it_gives_the_coordinators_line_and_no_counts() {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let coords = line("claude_code", Some("sonnet"), Some("low"));
    runs_on::set_defaults(&db, &s.you_id, Defaults { coordinators: coords.clone(), ..Default::default() }).unwrap();
    // a project without its Coordinator, and an agent that isn't one
    projects::create(&db, &s.you_id, ProjectInput { name: "No coordinator".into(), key: "NC".into(), ..Default::default() }).unwrap();
    team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "Dev".into(), role_key: "developer".into(), ..Default::default() }).unwrap();
    assert_eq!(runs_on::coordinators(&db).unwrap(), CoordinatorsLine { line: Some(coords), counts: vec![] });
    // and it serialises with the card's names
    let v = serde_json::to_value(runs_on::coordinators(&db).unwrap()).unwrap();
    assert_eq!(v, serde_json::json!({"line": {"cli": "claude_code", "model": "sonnet", "effort": "low"}, "counts": []}));
}

#[test]
fn set_coordinators_puts_every_coordinator_on_the_pick_from_its_next_turn_also_one_with_its_own_line_or_runs_on() {
    let w = setup();
    // GA's Coordinator on its own line, UN's conversation on its own Runs on, UN archived
    w.own_line(&w.ga.id, "claude_code", "haiku", "low");
    chat::set_cli(&w.db, &w.you, &w.un.thread, Some("claude_code")).unwrap();
    w.archive(&w.un.project);
    // the Chief on its own line, the main chat on its own Runs on, an agent on its own line: none of them changes
    w.own_line(&w.chief, "claude_code", "haiku", "low");
    chat::set_cli(&w.db, &w.you, &w.main, Some(&w.claude2)).unwrap();
    let dev = team::add_agent(&w.db, &w.you, &w.team, AgentInput { name: "Dev".into(), role_key: "developer".into(), ..Default::default() }).unwrap();
    w.own_line(&dev, "claude_code", "sonnet", "medium");
    let before = runs_on::defaults(&w.db).unwrap();
    assert_eq!(runs_on::coordinators(&w.db).unwrap().line, None, "they differ before the pick");

    // the pill's pick: Claude 2, Sonnet 5.5, High
    let pick = line(&w.claude2, Some("sonnet"), Some("high"));
    assert_eq!(runs_on::set_coordinators(&w.db, &w.you, pick.clone()).unwrap(), pick, "it answers the line as saved");

    let d = runs_on::defaults(&w.db).unwrap();
    assert_eq!(d.coordinators, pick, "Settings → Defaults shows the Coordinators' line changed");
    assert_eq!((d.chief, d.agents), (before.chief, before.agents), "the other two lines stay");
    for c in w.coords() {
        assert!(w.member(&c.id).runs_on_default, "{}: on Default", c.project);
        assert_eq!(w.thread_cli(&c.thread), None, "{}: its conversation's own Runs on is cleared", c.project);
        assert_eq!(runs_on::thread(&w.db, &c.thread).unwrap(), pick, "{}: its next turn runs on the pick", c.project);
        assert_eq!(w.next_turn(c), (w.claude2.clone(), Some("sonnet".into())), "{}: the next turn records the pick", c.project);
        assert_eq!(runs_on::effective(&w.db, w.member(&c.id)).unwrap().effort.as_deref(), Some("high"), "{}: with High", c.project);
    }
    assert_eq!(w.agrees_with_threads(), CoordinatorsLine { line: Some(pick.clone()), counts: vec![count(&pick, 3)] });

    // the Chief, the main chat and the other agent keep theirs
    let chief = w.member(&w.chief);
    assert!(!chief.runs_on_default);
    assert_eq!((chief.adapter.as_deref(), chief.model.as_deref(), chief.effort.as_deref()), (Some("claude_code"), Some("haiku"), Some("low")));
    assert_eq!(w.thread_cli(&w.main).as_deref(), Some(w.claude2.as_str()));
    let d = w.member(&dev);
    assert!(!d.runs_on_default);
    assert_eq!((d.model.as_deref(), d.effort.as_deref()), (Some("sonnet"), Some("medium")));

    // the CLI's own model and effort: saved tidied
    let other = runs_on::set_coordinators(&w.db, &w.you, line(" claude_code ", Some(" "), None)).unwrap();
    assert_eq!(other, line("claude_code", None, None));
    assert_eq!(runs_on::defaults(&w.db).unwrap().coordinators, other);
    assert_eq!(runs_on::coordinators(&w.db).unwrap(), CoordinatorsLine { line: Some(other.clone()), counts: vec![count(&other, 3)] });
    assert_eq!(w.next_turn(&w.ht), ("claude_code".to_string(), None));
}

#[test]
fn set_coordinators_refuses_an_other_cli_an_unknown_cli_and_an_effort_the_cli_doesnt_take_and_changes_nothing() {
    let w = setup();
    w.own_line(&w.ga.id, "claude_code", "haiku", "low");
    chat::set_cli(&w.db, &w.you, &w.un.thread, Some(&w.claude2)).unwrap();
    let state = |w: &W| (runs_on::defaults(&w.db).unwrap(), w.coords().map(|c| {
        let m = w.member(&c.id);
        (m.runs_on_default, m.adapter, m.model, m.effort, w.thread_cli(&c.thread), runs_on::thread(&w.db, &c.thread).unwrap())
    }), runs_on::coordinators(&w.db).unwrap());
    let before = state(&w);
    assert_eq!(before.2.line, None);

    let refusals = [
        // HT-102: Codex runs the chat, but takes only its own efforts
        (line(&w.codex, Some("gpt-5-codex"), Some("banana")), "Coordinators: effort is minimal, low, medium, high, xhigh, max, ultra, not banana".to_string()),
        (line(&w.opencode, None, None), "Coordinators: the chat runs on Claude Code only, not OpenCode".to_string()),
        (line("no-such-cli", Some("sonnet"), None), "Coordinators: there is no coding CLI with id no-such-cli".to_string()),
        (line(&w.claude2, Some("sonnet"), Some("minimal")), "Coordinators: effort is low, medium, high, xhigh, max, not minimal".to_string()),
    ];
    for (pick, words) in refusals {
        let e = runs_on::set_coordinators(&w.db, &w.you, pick.clone()).unwrap_err().to_string();
        assert!(e.contains(&words), "{pick:?}: {e}");
        assert_eq!(state(&w), before, "{pick:?}: nothing changes");
    }
    // set_chief refuses the same with the same words, for the Chief
    let e = runs_on::set_chief(&w.db, &w.you, line(&w.opencode, None, None)).unwrap_err().to_string();
    assert!(e.contains("The Chief: the chat runs on Claude Code only, not OpenCode"), "{e}");
    // HT-102: and the Coordinators may go to Codex
    runs_on::set_coordinators(&w.db, &w.you, line(&w.codex, Some("gpt-5-codex"), Some("high"))).unwrap();
    assert_eq!(runs_on::defaults(&w.db).unwrap().coordinators, line(&w.codex, Some("gpt-5-codex"), Some("high")));
}

#[test]
fn the_pill_follows_a_change_in_settings_defaults_and_on_a_coordinators_own_form() {
    let w = setup();
    let pick = line(&w.claude2, Some("sonnet"), Some("high"));
    runs_on::set_coordinators(&w.db, &w.you, pick.clone()).unwrap();
    // Settings → Defaults changes the Coordinators' line: every Coordinator on Default follows it
    let haiku = line("claude_code", Some("haiku"), None);
    let mut d = runs_on::defaults(&w.db).unwrap();
    d.coordinators = haiku.clone();
    runs_on::set_defaults(&w.db, &w.you, d).unwrap();
    assert_eq!(w.agrees_with_threads(), CoordinatorsLine { line: Some(haiku.clone()), counts: vec![count(&haiku, 3)] });
    // a Coordinator's own form puts it on a line of its own: mixed
    w.own_line(&w.ht.id, "claude_code", "opus", "xhigh");
    let opus = line("claude_code", Some("opus"), Some("xhigh"));
    assert_eq!(w.agrees_with_threads(), CoordinatorsLine { line: None, counts: vec![count(&haiku, 2), count(&opus, 1)] });
}
