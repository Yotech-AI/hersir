//! The rules of the first-time setup (GA-444, src/onboarding.rs), which are the window's in src/lib/onboarding.ts: both
//! answer the same cases, in `onboarding_cases.json` beside this file (src/lib/onboardingTerminal.test.ts asks the window),
//! so a rule, limit or text changed on one side alone fails on the other. Then what only the terminal has: its sentences
//! when there is no chat, and the free names for the servers from Claude Code.
use gizai_core::clis::Cli;
use gizai_core::mcp_servers::{McpServer, name_problem};
use gizai_core::project_scan::FoundRepo;
use hersir_tui::model::McpCandidate;
use hersir_tui::onboarding::*;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Deserialize)]
struct Cases {
    now: i64,
    texts: Value,
    owners: Vec<(Option<String>, Option<String>)>,
    clients: Vec<(String, String)>,
    keys: Vec<(String, Vec<String>, String)>,
    clis: Vec<ClisCase>,
    setups: Vec<SetupCase>,
}

#[derive(Deserialize)]
struct ClisCase {
    listed: Vec<CliStatus>,
    found: Vec<Cli>,
    want: Value,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExistingCase {
    key: String,
    repo_path: Option<String>,
}

#[derive(Deserialize)]
struct Chief {
    path: String,
    problem: Option<String>,
}

#[derive(Deserialize)]
struct SetupCase {
    name: String,
    repos: Vec<FoundRepo>,
    you: Option<String>,
    picked: Option<Vec<String>>,
    existing: Vec<ExistingCase>,
    folder: Option<String>,
    chief: Option<Chief>,
    claude: bool,
    access: String,
    want: Value,
}

fn cases() -> Cases {
    serde_json::from_str(include_str!("onboarding_cases.json")).unwrap()
}

#[test]
fn the_texts_are_the_windows() {
    let want = cases().texts;
    assert_eq!(WELCOME, want["welcome"]);
    assert_eq!(CLAUDE_CODE_DOCS, want["docs"]);
    assert_eq!(json!(KNOWN_CLIS), want["known"]);
    assert_eq!(SEED_TEMPLATE, want["seed"]);
    let access: Vec<_> = ACCESS.iter().map(|(a, title, line)| (a.key(), title, line)).collect();
    assert_eq!(json!(access), want["access"]);
    for (level, title, _) in ACCESS {
        assert_eq!((Access::of(level.key()), level.title()), (*level, *title));
    }
    assert_eq!(Access::of("root"), Access::Careful);
}

/// GA-444's own two sentences, word for word; up to the Chief's pane they are the window's.
#[test]
fn why_there_is_no_chat_names_the_chiefs_pane() {
    assert_eq!(no_chat_note(false), "There's no chat with the Chief yet: it needs Claude Code, which isn't installed. Once it is, the Chief's pane starts it.");
    assert_eq!(no_chat_note(true), "The Chief's chat couldn't start. Ask in the Chief's pane instead.");
    let window = cases().texts["noChat"].clone();
    for (i, until) in [" Once it is,", " "].iter().enumerate() {
        let says = window[i].as_str().unwrap();
        let start = if i == 0 { says.split(until).next().unwrap() } else { "The Chief's chat couldn't start." };
        assert!(no_chat_note(i == 1).starts_with(start) && says.starts_with(start), "{says}");
    }
}

#[test]
fn owners_clients_and_keys_are_the_windows() {
    let c = cases();
    for (url, owner) in &c.owners {
        assert_eq!(&owner_of(url.as_deref()), owner, "{url:?}");
    }
    for (owner, name) in &c.clients {
        assert_eq!(&client_name(owner), name, "{owner}");
    }
    for (name, taken, key) in &c.keys {
        assert_eq!(&free_key(name, taken), key, "{name} {taken:?}");
    }
    assert!(c.owners.len() > 25 && c.clients.len() > 12 && c.keys.len() > 25);
}

#[test]
fn the_coding_clis_are_the_windows() {
    for c in cases().clis {
        let rows = cli_rows(&c.listed, &c.found);
        let got = json!({
            "rows": rows.iter().map(|r| json!([r.key, r.cli.name, r.built_in, r.problem])).collect::<Vec<_>>(),
            "claude": claude_code_found(&c.listed),
            "save": clis_to_save(&c.listed, &c.found),
            "agents": agents_cli(&rows),
        });
        assert_eq!(got, c.want);
    }
}

#[test]
fn the_same_folder_and_answers_make_what_the_window_makes() {
    let all = cases();
    assert!(all.setups.len() >= 14);
    for c in all.setups {
        let groups = group_repos(&c.repos, c.you.as_deref());
        let ticked = default_picks(&c.repos, all.now);
        let picked = c.picked.clone().unwrap_or_else(|| ticked.clone());
        let chief = c.chief.as_ref().map(|f| ChiefFolder { path: f.path.clone(), problem: f.problem.clone() });
        let level = access_that_holds(Access::of(&c.access), c.claude, chief.as_ref());
        let existing: Vec<Existing> = c.existing.iter().map(|p| Existing { key: p.key.clone(), repo_path: p.repo_path.clone() }).collect();
        let make = projects_to_make(&groups, &picked, &BTreeMap::new(), &existing);
        let readable = level != Access::Careful && chief.as_ref().is_some_and(|f| f.problem.is_none());
        let got = json!({
            "groups": groups.iter().map(|g| json!([g.key, g.client, g.repos.iter().map(|r| json!([r.name, repo_line(r, all.now)])).collect::<Vec<_>>()])).collect::<Vec<_>>(),
            "ticked": ticked,
            "picks": picks_line(&groups, &picked),
            "levels": ACCESS.iter().map(|(a, _, _)| { let l = access_line(*a, c.claude, chief.as_ref()); json!([a.key(), l.line, l.off]) }).collect::<Vec<_>>(),
            "level": level.key(),
            "make": make.iter().map(|p| json!([p.client, p.name, p.key, p.repo_path, p.repo_url, p.default_branch])).collect::<Vec<_>>(),
            "message": (!make.is_empty()).then(|| first_message(c.folder.as_deref(), &make, readable)),
        });
        for part in ["groups", "ticked", "picks", "levels", "level", "make", "message"] {
            assert_eq!(got[part], c.want[part], "{}: {part}", c.name);
        }
    }
}

/// The window renames a client during its setup, the terminal doesn't: the rule is ported with it (`names`), as in
/// src/lib/onboarding.test.ts.
#[test]
fn a_renamed_client_wins_and_an_emptied_name_is_its_own_again() {
    let repo = |name: &str, url: Option<&str>, at: i64| FoundRepo { path: format!("/p/{name}"), name: name.into(), remote_url: url.map(str::to_string), last_activity_at: Some(at), ..FoundRepo::default() };
    let repos = [repo("webshop", Some("https://github.com/groene-fiets/webshop"), 3), repo("sandbox", None, 1)];
    let groups = group_repos(&repos, None);
    let all: Vec<String> = repos.iter().map(|r| r.path.clone()).collect();
    let made = |name: &str| {
        let names = BTreeMap::from([("groene-fiets".to_string(), name.to_string())]);
        projects_to_make(&groups, &all, &names, &[]).into_iter().map(|p| (p.client, p.key)).collect::<Vec<_>>()
    };
    assert_eq!(made(" De Groene\nFiets "), [(Some("De Groene Fiets".to_string()), "WEBS".to_string()), (None, "SAND".to_string())]);
    assert_eq!(made("  ")[0].0.as_deref(), Some("Groene Fiets"));
}

/// Each file names the other, so a change goes into both.
#[test]
fn each_file_of_the_rules_names_the_other() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let read = |p: &str| std::fs::read_to_string(format!("{root}/{p}")).unwrap();
    assert!(read("src/lib/onboarding.ts").contains("crates/hersir-tui/src/onboarding.rs"));
    assert!(read("crates/hersir-tui/src/onboarding.rs").contains("src/lib/onboarding.ts"));
}

// ---- the terminal's own: the names of the servers from Claude Code ----

fn server(key: &str, name: &str) -> McpCandidate {
    McpCandidate { key: key.into(), name: name.into(), account: "Claude Code".into(), transport: "http".into(), url: format!("https://mcp.{name}.com/mcp"), ..McpCandidate::default() }
}

fn names(servers: &[(&str, &str)], existing: &[&str]) -> Vec<String> {
    let list: Vec<McpCandidate> = servers.iter().map(|(k, n)| server(k, n)).collect();
    let existing: Vec<String> = existing.iter().map(|n| n.to_string()).collect();
    let got = import_names(&list, &existing);
    // each is a name Hersir takes beside those there are and the others'
    let mut there: Vec<McpServer> = existing.iter().map(|n| McpServer { id: n.clone(), name: n.clone(), ..McpServer::default() }).collect();
    for s in &list {
        let name = &got[&s.key];
        assert_eq!(name_problem(&there, name, ""), None, "{name}");
        there.push(McpServer { id: name.clone(), name: name.clone(), ..McpServer::default() });
    }
    list.iter().map(|s| got[&s.key].clone()).collect()
}

#[test]
fn a_server_whose_name_is_taken_gets_the_first_free_number() {
    assert_eq!(names(&[("a", "figma"), ("b", "linear")], &["linear"]), ["figma", "linear-2"]);
    assert_eq!(names(&[("b", "linear")], &["linear", "linear-2", "linear-3"]), ["linear-4"]);
    // in two Claude Code accounts under one name: a name each, in the list's order
    assert_eq!(names(&[("a", "github"), ("b", "github"), ("c", "github-2")], &[]), ["github", "github-2", "github-2-2"]);
    // Hersir's own name is no one else's
    assert_ne!(names(&[("a", "hersir")], &[]), ["hersir"]);
}

#[test]
fn a_name_hersir_doesnt_take_becomes_one_it_does() {
    assert_eq!(names(&[("a", "my server")], &[]), ["my-server"]);
    assert_eq!(names(&[("a", "2fa")], &[]), ["server-2fa"]);
    for odd in ["", "   ", "--", "日本語", "a  b", "claude.ai Figma", &"x".repeat(80), "-lead", "end-"] {
        names(&[("a", odd), ("b", odd)], &[]);
    }
    let long = "x".repeat(64);
    let got = names(&[("a", &long)], &[&long]);
    assert!(got[0].len() <= 64 && got[0].ends_with("-2"), "{got:?}");
}

#[test]
fn where_a_server_is() {
    let cmd = McpCandidate { transport: "stdio".into(), command: "npx".into(), args: vec!["-y".into(), "@acme/mcp".into()], ..McpCandidate::default() };
    assert_eq!(server_where(&cmd), "npx -y @acme/mcp");
    assert_eq!(server_where(&server("a", "figma")), "https://mcp.figma.com/mcp");
}
