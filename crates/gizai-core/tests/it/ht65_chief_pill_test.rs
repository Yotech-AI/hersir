//! HT-65 QA, in core: the pill under the chat's text box (`runs_on::thread`, `runs_on::set_chief`).
//! - `thread`: what the next answer in a chat runs on: the chat's own Runs on (with its agent's model and effort), else its
//!   agent's own line, else its default line: the chief line for the Chief's chat, the coordinators line for a Coordinator's.
//!   It is the line the chat's next turn records.
//! - `set_chief`, in one write: the chief line becomes the pick, the Chief goes on Default and the main chat's own Runs on is
//!   cleared; the Coordinators' and the agents' lines stay. The next turn of the main chat records the pick.
//! - It refuses, changing nothing: Codex and an Other CLI ("the chat runs on Claude Code only", `chat_problem`'s words), a CLI
//!   Hersir doesn't know, and an effort the CLI doesn't take.
use gizai_core::clis::{self, Cli};
use gizai_core::db::Db;
use gizai_core::model::*;
use gizai_core::runs_on::{self, Defaults, Resolved, RunsOn};
use gizai_core::{chat, coordinator, projects, runs, seed, team};

fn line(cli: &str, model: Option<&str>, effort: Option<&str>) -> RunsOn {
    RunsOn { cli: cli.into(), model: model.map(str::to_string), effort: effort.map(str::to_string) }
}

struct W {
    db: Db,
    you: String,
    /// Settings → Coding CLIs: Codex, an Other CLI (OpenCode) and a second Claude Code account ("Claude 2").
    codex: String,
    opencode: String,
    claude2: String,
    /// Project HT, with its Coordinator.
    ht: String,
    /// The Chief, and the main chat.
    chief: String,
    main: String,
}

fn setup() -> W {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let saved = clis::save(&db, vec![
        Cli { name: "Codex".into(), kind: "codex".into(), command: "codex".into(), ..Default::default() },
        Cli { name: "OpenCode".into(), kind: "other".into(), command: "opencode".into(), ..Default::default() },
        Cli { name: "Claude 2".into(), kind: "claude_code".into(), command: "claude".into(), env: vec!["CLAUDE_CONFIG_DIR=~/.claude-2".into()], ..Default::default() },
    ]).unwrap();
    let id = |n: &str| saved.iter().find(|c| c.name == n).unwrap().id.clone();
    let ht = projects::create(&db, &s.you_id, ProjectInput { name: "Hersir trimmed".into(), key: "HT".into(), ..Default::default() }).unwrap();
    let chief = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    let (main, _) = chat::main_thread(&db, &s.you_id, &chief).unwrap();
    W { codex: id("Codex"), opencode: id("OpenCode"), claude2: id("Claude 2"), db, you: s.you_id, ht, chief, main }
}

impl W {
    fn member(&self, id: &str) -> team::Member {
        team::agent(&self.db, id).unwrap()
    }
    /// The Chief on a line of its own (off Default).
    fn chief_own(&self, cli: &str, model: &str, effort: &str) {
        let m = self.member(&self.chief);
        team::update_agent(&self.db, &self.you, &self.chief, AgentInput { name: m.name.clone(), role_key: m.role_key.clone(), adapter: cli.into(),
            model: Some(model.into()), effort: Some(effort.into()), chat_enabled: Some(true), runs_on_default: Some(false), ..Default::default() }).unwrap();
        assert!(!self.member(&self.chief).runs_on_default);
    }
    fn main_cli(&self) -> Option<String> {
        chat::get_thread(&self.db, &self.main).unwrap().cli
    }
    /// The CLI and model the chat's next turn records (`runs.adapter`, `runs.model`).
    fn next_turn(&self) -> (String, Option<String>) {
        let r = runs::create_chat(&self.db, &self.chief, &self.main, "S", "/tmp", "/tmp/t.jsonl").unwrap();
        let on = self.db.read(|c| Ok(c.query_row("SELECT adapter, model FROM runs WHERE id=?1", [&r], |r| Ok((r.get(0)?, r.get(1)?)))?)).unwrap();
        runs::finish(&self.db, &r, "succeeded", None, 0, 0, 0, None).unwrap();
        on
    }
}

#[test]
fn thread_is_the_chats_own_runs_on_else_its_agents_own_line_else_its_default_line() {
    let w = setup();
    let chief_line = line(&w.claude2, Some("opus"), Some("xhigh"));
    runs_on::set_defaults(&w.db, &w.you, Defaults { chief: chief_line.clone(), coordinators: line("claude_code", Some("haiku"), Some("low")),
        agents: line(&w.codex, None, None) }).unwrap();
    // the Chief on Default: the chief line
    assert!(w.member(&w.chief).runs_on_default);
    assert_eq!(runs_on::thread(&w.db, &w.main).unwrap(), chief_line);
    assert_eq!(w.next_turn(), (w.claude2.clone(), Some("opus".into())), "the line its next turn runs on");
    // the Chief on its own line
    w.chief_own("claude_code", "sonnet", "low");
    assert_eq!(runs_on::thread(&w.db, &w.main).unwrap(), line("claude_code", Some("sonnet"), Some("low")));
    assert_eq!(w.next_turn(), ("claude_code".to_string(), Some("sonnet".into())));
    // the chat's own Runs on: that CLI, with its agent's model and effort
    chat::set_cli(&w.db, &w.you, &w.main, Some(&w.claude2)).unwrap();
    assert_eq!(runs_on::thread(&w.db, &w.main).unwrap(), line(&w.claude2, Some("sonnet"), Some("low")));
    // a Coordinator's chat: the coordinators line while it is on Default, else its own
    let ht_c = coordinator::ensure(&w.db, &w.you, &w.ht).unwrap().expect("HT's Coordinator");
    let ht_t = coordinator::thread(&w.db, &w.you, &w.ht).unwrap();
    assert_eq!(runs_on::thread(&w.db, &ht_t).unwrap(), line("claude_code", Some("haiku"), Some("low")));
    let m = w.member(&ht_c);
    team::update_agent(&w.db, &w.you, &ht_c, AgentInput { name: m.name.clone(), role_key: m.role_key.clone(), adapter: w.claude2.clone(),
        model: Some("opus".into()), effort: Some("max".into()), instructions_md: m.instructions_md.clone(), ..Default::default() }).unwrap();
    assert_eq!(runs_on::thread(&w.db, &ht_t).unwrap(), line(&w.claude2, Some("opus"), Some("max")));
    // a chat that isn't there
    assert!(runs_on::thread(&w.db, "no-such-chat").is_err());
}

#[test]
fn set_chief_sets_the_chief_line_puts_the_chief_on_default_and_clears_the_main_chats_runs_on() {
    let w = setup();
    let coords = line("claude_code", Some("haiku"), Some("low"));
    let agents = line(&w.codex, Some("gpt-5-codex"), Some("high"));
    runs_on::set_defaults(&w.db, &w.you, Defaults { chief: line("claude_code", Some("opus"), Some("high")), coordinators: coords.clone(),
        agents: agents.clone() }).unwrap();
    w.chief_own(&w.claude2, "haiku", "low");
    chat::set_cli(&w.db, &w.you, &w.main, Some(&w.claude2)).unwrap();
    assert_eq!(w.main_cli().as_deref(), Some(w.claude2.as_str()));

    let pick = line("claude_code", Some("sonnet"), Some("medium"));
    assert_eq!(runs_on::set_chief(&w.db, &w.you, pick.clone()).unwrap(), pick, "it answers the line as saved");
    let d = runs_on::defaults(&w.db).unwrap();
    assert_eq!(d.chief, pick, "Settings → Defaults shows the Chief's line changed");
    assert_eq!((d.coordinators, d.agents), (coords, agents), "the other two lines stay");
    assert!(w.member(&w.chief).runs_on_default, "the Chief goes on Default");
    assert_eq!(w.main_cli(), None, "the main chat's own Runs on is cleared");
    assert_eq!(runs_on::chief(&w.db).unwrap(), Resolved { cli: "claude_code".into(), model: Some("sonnet".into()), effort: Some("medium".into()),
        from: "default".into() });
    assert_eq!(runs_on::thread(&w.db, &w.main).unwrap(), pick);
    assert_eq!(w.next_turn(), ("claude_code".to_string(), Some("sonnet".into())), "the next answer runs on the pick");

    // another account, the CLI's own model and effort: saved tidied
    let other = runs_on::set_chief(&w.db, &w.you, line(&format!(" {} ", w.claude2), Some(" "), None)).unwrap();
    assert_eq!(other, line(&w.claude2, None, None));
    assert_eq!(runs_on::defaults(&w.db).unwrap().chief, other);
    assert_eq!(runs_on::thread(&w.db, &w.main).unwrap(), other);
    assert_eq!(w.next_turn(), (w.claude2.clone(), None));
}

#[test]
fn set_chief_refuses_an_other_cli_an_unknown_cli_and_an_effort_the_cli_doesnt_take_and_changes_nothing() {
    let w = setup();
    runs_on::set_defaults(&w.db, &w.you, Defaults { chief: line("claude_code", Some("opus"), Some("high")), ..Default::default() }).unwrap();
    w.chief_own(&w.claude2, "haiku", "low");
    chat::set_cli(&w.db, &w.you, &w.main, Some(&w.claude2)).unwrap();
    let before = (runs_on::defaults(&w.db).unwrap(), w.member(&w.chief), w.main_cli(), runs_on::thread(&w.db, &w.main).unwrap());

    let refusals = [
        // HT-102: Codex runs the chat, but takes only its own efforts
        (line(&w.codex, Some("gpt-5-codex"), Some("banana")), "The Chief: effort is minimal, low, medium, high, xhigh, max, ultra, not banana".to_string()),
        (line(&w.opencode, None, None), "The Chief: the chat runs on Claude Code only, not OpenCode".to_string()),
        (line("no-such-cli", Some("sonnet"), None), "The Chief: there is no coding CLI with id no-such-cli".to_string()),
        (line("claude_code", Some("sonnet"), Some("minimal")), "The Chief: effort is low, medium, high, xhigh, max, not minimal".to_string()),
    ];
    for (pick, words) in refusals {
        let e = runs_on::set_chief(&w.db, &w.you, pick.clone()).unwrap_err().to_string();
        assert!(e.contains(&words), "{pick:?}: {e}");
        let after = (runs_on::defaults(&w.db).unwrap(), w.member(&w.chief), w.main_cli(), runs_on::thread(&w.db, &w.main).unwrap());
        assert_eq!(after.0, before.0, "{pick:?}: the chief line stays");
        assert!(!after.1.runs_on_default, "{pick:?}: the Chief stays on its own line");
        assert_eq!((after.1.adapter, after.1.model, after.1.effort), (before.1.adapter.clone(), before.1.model.clone(), before.1.effort.clone()));
        assert_eq!(after.2, before.2, "{pick:?}: the main chat keeps its Runs on");
        assert_eq!(after.3, before.3, "{pick:?}: the next answer runs on what it did");
    }
    assert!(runs_on::set_chief(&w.db, &w.you, line(&w.opencode, None, None)).unwrap_err().to_string().contains("the chat runs on Claude Code only"));
    // HT-102: Codex can be the Chief's
    runs_on::set_chief(&w.db, &w.you, line(&w.codex, Some("gpt-5-codex"), Some("high"))).unwrap();
    assert_eq!(runs_on::defaults(&w.db).unwrap().chief, line(&w.codex, Some("gpt-5-codex"), Some("high")), "the chief line is on Codex");
    assert!(w.member(&w.chief).runs_on_default, "and the Chief on Default");
}
