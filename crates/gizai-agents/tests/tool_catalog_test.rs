// GA-55: the coding CLIs' own tools. Gizai's catalog per CLI, merged with what Claude Code reports in its init line (never
// only one of them), and the Web switches on each CLI's command line.
// HT-20: the agent form has no Tools section any more, so Ask Claude Code again (`ask_claude`) and the tools a run's init
// line named (`log_tools`) went, with their tests; the switches as saved still reach Codex's and Gemini's command lines.
// HT-76: since HT-19 a card's Claude Code run goes on your CLI's own setup (`ClaudeArgs::own_setup`), and since HT-21
// Hersir has no allowed commands of its own (`Bash(git status:*)` went). So a Claude Code run's command line is the same
// whatever the Web and the Slash commands and skills switches say: your settings decide the web, your hooks, slash
// commands and skills, and a tool they don't allow asks in the chat. Claude in Chrome stays out of every run.
use gizai_agents::cli::{self, CliSpec, Kind, TaskRun, WebTools};
use gizai_agents::tool_catalog::{self, how};

fn spec(kind: Kind) -> CliSpec {
    CliSpec { kind, bin: "/bin/fake".into(), env: vec![], args: String::new() }
}

fn web(search: bool, fetch: bool, domains: &[&str]) -> WebTools {
    WebTools { search, fetch, fetch_domains: domains.iter().map(|d| d.to_string()).collect() }
}

fn args_of(kind: Kind, w: WebTools) -> Vec<String> {
    cli::task_exec(&spec(kind), &TaskRun { prompt: "Do the card".into(), session_id: "S-1".into(),
                                          web: w, ..Default::default() }).args
}

/// The values after `flag`, up to the next `--` option. GA-318: `--allowedTools` and `--disallowedTools` go as one argument,
/// `<flag>=<rule>,<rule>,…`: their rules, split at the commas outside parentheses as Claude Code splits them.
fn values(argv: &[String], flag: &str) -> Vec<String> {
    if flag.ends_with("Tools") {
        assert!(!argv.iter().any(|a| a == flag), "GA-318: {flag} as an argument of its own: {argv:?}");
        let prefix = format!("{flag}=");
        let Some(v) = argv.iter().find_map(|a| a.strip_prefix(prefix.as_str())) else { return vec![] };
        let (mut out, mut rule, mut depth) = (vec![], String::new(), 0);
        for c in v.chars() {
            match c {
                ',' if depth == 0 => out.push(std::mem::take(&mut rule)),
                _ => {
                    depth += (c == '(') as i32 - (c == ')') as i32;
                    rule.push(c);
                }
            }
        }
        out.push(rule);
        return out;
    }
    let Some(at) = argv.iter().position(|a| a == flag) else { return vec![] };
    argv[at + 1..].iter().take_while(|a| !a.starts_with("--")).cloned().collect()
}

/// `-c` values, in order.
fn configs(args: &[String]) -> Vec<String> {
    args.windows(2).filter(|w| w[0] == "-c").map(|w| w[1].clone()).collect()
}

fn no_chrome(args: &[String]) {
    assert!(!args.iter().any(|a| a == "--chrome" || a.starts_with("--chrome=") || a == "--chrome-native-host"), "Claude in Chrome is never used: {args:?}");
}

/// HT-19: a card's Claude Code run's whole command line, starting its session (`--session-id`) or continuing it
/// (`--resume`): the permission questions over stdio, the permission mode found (acceptEdits when none is set), and your
/// settings with the project's (`--setting-sources user,project,local`).
fn own_setup_line(start: &str) -> Vec<String> {
    ["-p", "--output-format", "stream-json", "--verbose", "--input-format", "stream-json", "--permission-prompt-tool", "stdio", start, "S-1",
     "--permission-mode", "acceptEdits", "--setting-sources", "user,project,local"].map(String::from).to_vec()
}

/// HT-19 and HT-21: nothing of Hersir's own on a Claude Code run's command line. No Claude in Chrome; no allowed tools
/// (no web tools, no `SlashCommand` or `Skill`, no `Bash(git status:*)`) and no `--tools` list; no hooks or slash
/// commands switched off (`--settings {"disableAllHooks":true}`, `--disable-slash-commands`): your hooks, slash commands
/// and skills come with your settings; no MCP config of Hersir's and no `--strict-mcp-config`.
fn nothing_of_hersirs(a: &[String]) {
    no_chrome(a);
    assert!(values(a, "--allowedTools").is_empty(), "no allowed tools of Hersir's: {a:?}");
    let all = a.join(" ");
    for gone in ["--allowedTools", "--tools", "--settings", "disableAllHooks", "--disable-slash-commands", "--strict-mcp-config", "--mcp-config",
                 "--restricted", "WebSearch", "WebFetch", "SlashCommand", "Skill", "Bash("] {
        assert!(!all.contains(gone), "{gone} in {a:?}");
    }
}

// ---- the Web switches on the command line ----

#[test]
fn a_claude_code_run_goes_by_your_settings_for_the_web_whatever_the_switches_and_never_gets_chrome() {
    let off = args_of(Kind::ClaudeCode, WebTools::default());
    assert_eq!(off, own_setup_line("--session-id"), "off by default");
    nothing_of_hersirs(&off);
    for (w, want) in [
        (web(true, false, &[]), vec!["WebSearch"]),
        (web(false, true, &[]), vec!["WebFetch"]),
        (web(true, true, &[]), vec!["WebSearch", "WebFetch"]),
        (web(false, true, &["docs.rs", "*.laravel.com"]), vec!["WebFetch(domain:docs.rs)", "WebFetch(domain:*.laravel.com)"]),
        (web(true, true, &["docs.rs"]), vec!["WebSearch", "WebFetch(domain:docs.rs)"]),
        // a domain list with fetching off gives nothing
        (web(false, false, &["docs.rs"]), vec![]),
    ] {
        // each switch keeps its own Claude Code rules
        assert_eq!(tool_catalog::claude_web_rules(w.search, w.fetch, &w.fetch_domains), want, "{w:?}");
        // but none of them reaches a run (HT-19): your Claude Code settings allow the web, or it asks in the chat
        let a = args_of(Kind::ClaudeCode, w.clone());
        assert_eq!(a, off, "{w:?}: the Web switches change nothing on a Claude Code run");
        nothing_of_hersirs(&a);
    }
}

#[test]
fn chat_gets_the_web_tool_names_for_its_tools_list_only_when_on() {
    assert!(tool_catalog::claude_web_names(false, false).is_empty());
    assert_eq!(tool_catalog::claude_web_names(true, false), ["WebSearch"]);
    assert_eq!(tool_catalog::claude_web_names(false, true), ["WebFetch"]);
    assert_eq!(tool_catalog::claude_web_names(true, true), ["WebSearch", "WebFetch"]);
    assert!(tool_catalog::claude_web_rules(false, false, &["docs.rs".into()]).is_empty());
}

#[test]
fn codex_gets_live_web_search_only_when_on_and_disabled_otherwise() {
    for (w, want) in [(WebTools::default(), r#"web_search="disabled""#), (web(true, false, &[]), r#"web_search="live""#),
                      (web(false, true, &[]), r#"web_search="disabled""#), (web(true, true, &["docs.rs"]), r#"web_search="live""#)] {
        let a = args_of(Kind::Codex, w.clone());
        let web_lines: Vec<String> = configs(&a).into_iter().filter(|c| c.starts_with("web_search")).collect();
        assert_eq!(web_lines, [want], "{w:?}: {a:?}");
        assert!(!configs(&a).iter().any(|c| c.starts_with("mcp_servers")), "no MCP servers for Codex yet: {a:?}");
        assert!(!a.iter().any(|x| x.contains("WebFetch") || x.contains("web_fetch")), "Codex has no fetch tool: {a:?}");
    }
}

#[test]
fn gemini_gets_web_fetch_only_when_on_and_nothing_else_from_the_web_switches() {
    let off = args_of(Kind::Gemini, WebTools::default());
    assert!(!off.iter().any(|a| a.contains("web_fetch") || a.contains("google_web_search")), "{off:?}");
    let on = args_of(Kind::Gemini, web(false, true, &[]));
    assert_eq!(on.iter().filter(|a| *a == "--allowed-tools=web_fetch").count(), 1, "{on:?}");
    let search = args_of(Kind::Gemini, web(true, false, &[]));
    assert_eq!(search, off, "Gemini's web search is its own policy's: the switch changes nothing on its command line");
    // GA-263: only the run's own MCP servers (none here: one empty name), and no extensions
    let names = on.iter().position(|a| a == "--allowed-mcp-server-names").expect("--allowed-mcp-server-names");
    assert_eq!(on[names + 1], "", "{on:?}");
    let rest: Vec<&String> = on.iter().enumerate().filter(|(i, _)| *i != names).map(|(_, a)| a).collect();
    assert!(!rest.iter().any(|a| a.contains("mcp") || a.contains("settings")), "no MCP servers or settings files for Gemini: {on:?}");
}

#[test]
fn another_cli_gets_nothing_from_the_web_switches() {
    assert_eq!(args_of(Kind::Other, web(true, true, &["docs.rs"])), args_of(Kind::Other, WebTools::default()));
}

// ---- Slash commands and skills on the command line (GA-93) ----

fn slash_args(kind: Kind, on: bool, resume: bool) -> Vec<String> {
    cli::task_exec(&spec(kind), &TaskRun { prompt: "Do the card".into(), session_id: "S-1".into(), resume,
                                          slash_commands: on, ..Default::default() }).args
}

#[test]
fn a_claude_code_run_with_slash_commands_and_skills_on_gets_yours_and_your_hooks_from_your_settings() {
    for resume in [false, true] {
        let a = slash_args(Kind::ClaudeCode, true, resume);
        // your slash commands and skills come with your settings: none switched off, none allowed by Hersir
        assert!(!a.iter().any(|x| x == "--disable-slash-commands"), "resume {resume}: {a:?}");
        assert!(values(&a, "--allowedTools").is_empty(), "resume {resume}: {a:?}");
        // your hooks too (no disableAllHooks), and settings come from yours and the project's
        assert!(values(&a, "--settings").is_empty(), "{a:?}");
        assert_eq!(values(&a, "--setting-sources"), ["user,project,local"], "{a:?}");
        assert!(!a.iter().any(|x| x == "--restricted" || x == "--tools"), "{a:?}");
        assert_eq!(a.iter().any(|x| x == "--resume"), resume, "{a:?}");
        nothing_of_hersirs(&a);
    }
    // with the Web switches on too, still nothing of Hersir's
    let a = cli::task_exec(&spec(Kind::ClaudeCode), &TaskRun { prompt: "p".into(), session_id: "S-1".into(), web: web(true, true, &["docs.rs"]),
                                                                slash_commands: true, ..Default::default() }).args;
    assert_eq!(a, own_setup_line("--session-id"), "{a:?}");
}

#[test]
fn a_claude_code_run_has_the_same_command_line_with_slash_commands_and_skills_off_or_on() {
    for resume in [false, true] {
        let start = if resume { "--resume" } else { "--session-id" };
        // the command line a task run has since HT-19, word for word
        let off = slash_args(Kind::ClaudeCode, false, resume);
        assert_eq!(off, own_setup_line(start), "resume {resume}");
        nothing_of_hersirs(&off);
        // on, it is the same: the switch no longer changes a Claude Code run
        assert_eq!(slash_args(Kind::ClaudeCode, true, resume), off, "resume {resume}");
    }
    // the switch's own Claude Code tools stay as they were
    assert!(tool_catalog::claude_slash_tools(false).is_empty());
    assert_eq!(tool_catalog::claude_slash_tools(true), ["SlashCommand", "Skill"]);
}

#[test]
fn codex_gemini_and_other_clis_get_nothing_from_the_slash_commands_and_skills_switch() {
    for kind in [Kind::Codex, Kind::Gemini, Kind::Other] {
        for resume in [false, true] {
            let (off, on) = (slash_args(kind, false, resume), slash_args(kind, true, resume));
            assert_eq!(on, off, "{kind:?} resume {resume}");
            assert!(!on.iter().any(|x| x.contains("SlashCommand") || x.contains("Skill") || x.contains("activate_skill")), "{kind:?}: {on:?}");
        }
    }
}

#[test]
fn only_claude_code_can_have_slash_commands_and_skills_and_the_others_say_why() {
    assert_eq!(tool_catalog::slash_support(Kind::ClaudeCode), None);
    for (kind, name) in [(Kind::Codex, "Codex"), (Kind::Gemini, "Gemini")] {
        let why = tool_catalog::slash_support(kind).unwrap_or_else(|| panic!("{kind:?} has no reason"));
        assert!(why.contains(name) && why.contains("stay off") && !why.contains('\n'), "{kind:?}: {why}");
    }
    assert!(tool_catalog::slash_support(Kind::Other).is_some_and(|w| !w.is_empty()));
    // a built-in tool switch can't give them: only Slash commands and skills does
    for kind in [Kind::ClaudeCode, Kind::Codex, Kind::Gemini] {
        for id in ["SlashCommand", "Skill"] {
            assert!(!tool_catalog::switchable(kind, id), "{kind:?} {id}");
        }
    }
    // in the allowed commands, in any form, they are left out of a run
    for t in ["SlashCommand", "Skill", "SlashCommand(/design)", "Skill(frontend-design)", " Skill "] {
        assert!(tool_catalog::only_by_switch(t), "{t}");
    }
}

// ---- the catalog ----

#[test]
fn every_catalog_tool_says_in_one_line_what_it_allows_and_how_risky_it_is() {
    let groups = ["web", "browser", "files", "commands", "agents", "planning", "other"];
    let hows = [how::WEB, how::SLASH, how::SWITCH, how::ALWAYS, how::ELSEWHERE, how::OFF];
    for kind in [Kind::ClaudeCode, Kind::Codex, Kind::Gemini] {
        let c = tool_catalog::catalog(kind);
        assert!(!c.is_empty(), "{kind:?}");
        let mut ids: Vec<&str> = c.iter().map(|t| t.id.as_str()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), c.len(), "{kind:?}: an id twice");
        for t in &c {
            let d = &t.description;
            assert!(!d.is_empty() && !d.contains('\n') && d.ends_with('.') && d.len() <= 160, "{kind:?} {}: one line: {d:?}", t.id);
            assert!(["low", "medium", "high"].contains(&t.risk.as_str()), "{kind:?} {}: {}", t.id, t.risk);
            assert!(groups.contains(&t.group.as_str()) && hows.contains(&t.how.as_str()), "{kind:?} {}: {} {}", t.id, t.group, t.how);
            assert!(!t.label.is_empty() && !t.reported, "{kind:?} {}", t.id);
            if [how::ALWAYS, how::ELSEWHERE, how::OFF].contains(&t.how.as_str()) {
                assert!(!t.note.is_empty() && !t.note.contains('\n'), "{kind:?} {}: says why or where", t.id);
            }
            // nothing the catalog knows gets a switch of its own: the Web switches and unknown reported tools only
            assert_ne!(t.how, how::SWITCH, "{kind:?} {}", t.id);
        }
    }
}

#[test]
fn the_claude_code_catalog_has_the_cards_tools_with_slash_commands_and_skills_as_one_switch() {
    let c = tool_catalog::catalog(Kind::ClaudeCode);
    for id in ["Read", "Glob", "Grep", "Edit", "Write", "NotebookEdit", "Bash", "BashOutput", "KillShell", "WebSearch", "WebFetch", "Task", "Agent",
               "TodoWrite", "ExitPlanMode", "AskUserQuestion", "Skill", "SlashCommand"] {
        assert!(c.iter().any(|t| t.id == id), "{id} missing from the catalog");
    }
    let get = |id: &str| tool_catalog::find(Kind::ClaudeCode, id).unwrap();
    for id in ["WebSearch", "WebFetch"] {
        assert_eq!((get(id).group.as_str(), get(id).how.as_str()), ("web", how::WEB), "{id}");
    }
    assert_eq!(get("WebFetch").risk, "high");
    // GA-93: SlashCommand and Skill are one switch, Slash commands and skills, medium risk, with the card's line
    let line = "Lets the agent run your slash commands and skills, like /design, including those from plugins; they can steer the run.";
    for id in ["SlashCommand", "Skill"] {
        let t = get(id);
        assert_eq!((t.label.as_str(), t.group.as_str(), t.risk.as_str(), t.how.as_str(), t.description.as_str()),
                   ("Slash commands and skills", "other", "medium", how::SLASH, line), "{id}");
    }
    let slash: Vec<String> = tool_catalog::catalog(Kind::ClaudeCode).into_iter().filter(|t| t.how == how::SLASH).map(|t| t.id).collect();
    assert_eq!(slash, ["SlashCommand", "Skill"], "only these two take the switch");
    for kind in [Kind::Codex, Kind::Gemini, Kind::Other] {
        assert!(!tool_catalog::catalog(kind).iter().any(|t| t.how == how::SLASH), "{kind:?}");
    }
    assert_eq!(get("AskUserQuestion").how, how::OFF);
    assert_eq!(get("Bash").risk, "high");
    assert!(tool_catalog::source_note(Kind::ClaudeCode).is_none(), "Claude Code's list is read from Claude Code");
}

#[test]
fn codex_and_gemini_lists_are_the_catalog_labelled_as_such_with_what_they_cant_take_off_and_why() {
    for kind in [Kind::Codex, Kind::Gemini] {
        let note = tool_catalog::source_note(kind).unwrap();
        assert!(note.starts_with("From Hersir's catalog"), "{kind:?}: {note}");
    }
    let codex = |id: &str| tool_catalog::find(Kind::Codex, id).unwrap();
    assert_eq!(codex("web_search").how, how::WEB);
    assert_eq!(codex("web_fetch").how, how::OFF);
    assert!(codex("web_fetch").note.contains("Codex"));
    let gemini = |id: &str| tool_catalog::find(Kind::Gemini, id).unwrap();
    assert_eq!(gemini("web_fetch").how, how::WEB);
    assert_eq!(gemini("google_web_search").how, how::ALWAYS, "Gemini searches by its own policy");
    assert!(gemini("google_web_search").note.contains("policy"));
    assert_eq!(gemini("save_memory").how, how::OFF, "it would write in ~/.gemini");
    assert!(tool_catalog::catalog(Kind::Other).is_empty());
}

#[test]
fn what_a_cli_cant_take_of_the_web_switches_is_disabled_with_the_reason() {
    assert_eq!(tool_catalog::web_support(Kind::ClaudeCode), (None, None, None));
    let (search, fetch, domains) = tool_catalog::web_support(Kind::Codex);
    assert!(search.is_none() && fetch.is_some_and(|w| w.contains("Codex")) && domains.is_some());
    let (search, fetch, domains) = tool_catalog::web_support(Kind::Gemini);
    assert!(search.is_some_and(|w| w.contains("Gemini")) && fetch.is_none() && domains.is_some_and(|w| w.contains("domains")));
    let (search, fetch, domains) = tool_catalog::web_support(Kind::Other);
    assert!(search.is_some() && fetch.is_some() && domains.is_some());
}

#[test]
fn a_run_leaves_web_and_built_in_tools_with_a_switch_out_of_the_allowed_commands_and_keeps_the_rest() {
    // only the switches give these: an allowed commands entry for them is left out of a run
    for t in ["WebSearch", "WebFetch", "WebFetch(domain:evil.example)", " WebFetch (domain:docs.rs)", "FancyNewTool", "FancyNewTool(x)",
              "Skill", "SlashCommand", "AskUserQuestion", "SendMessage", "CronCreate", "EnterWorktree", "websearch", "bash(git status:*)"] {
        assert!(tool_catalog::only_by_switch(t), "{t} is left out");
    }
    // commands, the CLI's always-on tools, what the permission mode gives and MCP tools stay
    for t in ["Bash(git status:*)", "Bash(npm test:*)", "Bash", "Read", "Read(//srv/docs/**)", "Glob", "Grep", "Edit", "Edit(//srv/docs/**)",
              "Write", "NotebookEdit", "ExitPlanMode", "TodoWrite", "Task", "mcp__otus__get_card", "mcp__chrome-devtools", "bad name!"] {
        assert!(!tool_catalog::only_by_switch(t), "{t} stays");
    }
}

#[test]
fn only_a_cli_that_searches_the_web_whatever_the_switches_counts_as_on_the_web_in_every_run() {
    assert!(tool_catalog::web_in_every_run(Kind::Gemini), "google_web_search is always on");
    for kind in [Kind::ClaudeCode, Kind::Codex, Kind::Other] {
        assert!(!tool_catalog::web_in_every_run(kind), "{kind:?}: its web tools come from the switches");
    }
}

// ---- what Claude Code reports ----

#[test]
fn the_list_is_the_catalog_marked_with_what_claude_code_reported_and_an_unknown_tool_under_other_off_with_risk_unknown() {
    let reported: Vec<String> = ["Read", "WebSearch", "FancyNewTool", "mcp__chrome-devtools__click", "bad name!", "FancyNewTool"].map(String::from).to_vec();
    let catalog = tool_catalog::catalog(Kind::ClaudeCode);
    let m = tool_catalog::merged(Kind::ClaudeCode, Some(&reported));
    assert_eq!(m.len(), catalog.len() + 1, "only FancyNewTool is added, once: {:?}", m.iter().map(|t| &t.id).collect::<Vec<_>>());
    let get = |id: &str| m.iter().find(|t| t.id == id).unwrap_or_else(|| panic!("{id} missing"));
    assert!(get("Read").reported && get("WebSearch").reported);
    assert!(!get("Glob").reported, "a catalog tool the CLI didn't name stays in the list, not marked");
    let fancy = get("FancyNewTool");
    assert_eq!((fancy.group.as_str(), fancy.risk.as_str(), fancy.how.as_str(), fancy.reported), ("other", "unknown", how::SWITCH, true));
    assert!(!fancy.description.is_empty() && !fancy.description.contains('\n'));
    assert_eq!(m.last().map(|t| t.id.as_str()), Some("FancyNewTool"), "after the catalog's own");
    assert!(tool_catalog::switchable(Kind::ClaudeCode, "FancyNewTool"));
    for id in ["Read", "Skill", "Bash", "WebSearch", "mcp__chrome-devtools", "bad name!"] {
        assert!(!tool_catalog::switchable(Kind::ClaudeCode, id), "{id}");
    }
    assert!(!tool_catalog::switchable(Kind::Codex, "FancyNewTool") && !tool_catalog::switchable(Kind::Gemini, "FancyNewTool"));
    // never asked: the catalog alone, nothing marked
    assert_eq!(tool_catalog::merged(Kind::ClaudeCode, None), catalog);
    // Codex and Gemini can't be asked: nothing is added to their catalog
    assert_eq!(tool_catalog::merged(Kind::Codex, Some(&reported)).len(), tool_catalog::catalog(Kind::Codex).len());
}
