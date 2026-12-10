//! The first-time setup in the terminal (GA-444, src/setup.rs), on a small Hersir of the test's own (`World`): a new
//! install with a projects folder, the coding CLIs found, two team templates and two servers in Claude Code. The same
//! world as the window's test (src/pages/OnboardingPage.test.tsx), so Enter all the way must make the same here: the
//! clients, projects, keys, CLIs, what finish_onboarding gets and its first message. `World` keeps each call, can refuse
//! one once, and can answer late (`World::late`), as the Hersir on this computer does.
use crate::fake::{FakeHersir, Folder};
#[cfg(target_os = "linux")]
use crate::fake::KEY;
use crate::support::{NOW, Screen, demo_json, no_color, snapshot};
use hersir_tui::demo::DemoSource;
use hersir_tui::source::{Answer, Commands, Connection, Pending, Source, SourceError};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const CODE: &str = "/home/ada/code";
const WORK: &str = "/home/ada/work";
const DAY: i64 = 86_400_000;
const WELCOME: &str = gizai_core::onboarding::WELCOME;
const CLOSED: &str = "Setup closed. >setup opens it again, >setup skip leaves it for good.";
const ALREADY: &str = "Hersir is set up already.";

// ---- the world ----

struct World {
    waits: bool,
    you: String,
    claude: bool,
    listed: Vec<Value>,
    found: Vec<Value>,
    account: Option<String>,
    guess: Option<String>,
    folders: BTreeMap<String, Value>,
    /// Why the agent form refuses a folder.
    refused: BTreeMap<String, String>,
    servers: Vec<Value>,
    /// Hersir's own MCP servers, by name.
    have: Vec<String>,
    clients: Vec<(String, String)>,
    /// The projects made: their input, as saved.
    projects: Vec<Value>,
    teams: Vec<(String, String)>,
    chat: Option<String>,
    /// The project whose save is refused once, or a command's name.
    fails_once: Option<(String, String)>,
    calls: Vec<(String, Value)>,
    /// Answers come when the test lets them (`Hersir::let_one`): what waits.
    late: bool,
    waiting: Vec<(String, Value, Sender<Answer<Value>>)>,
}

fn repo(folder: &str, name: &str, owner: Option<&str>, days: i64) -> Value {
    json!({ "path": format!("{folder}/{name}"), "name": name, "remoteUrl": owner.map(|o| format!("https://github.com/{o}/{name}")), "branch": "main",
            "stack": ["Laravel"], "lastActivityAt": NOW - days * DAY, "project": null })
}

fn scan(folder: &str, repos: Vec<Value>, problems: &[&str]) -> Value {
    json!({ "folder": folder, "repos": repos, "problems": problems })
}

fn server(key: &str, name: &str, clash: Option<&str>, already: bool) -> Value {
    json!({ "key": key, "name": name, "account": "Claude Code", "scope": "user", "folder": null, "transport": "http", "command": "", "args": [],
            "url": format!("https://mcp.{name}.com/mcp"), "envNames": [], "headerNames": [], "already": already, "clash": clash })
}

fn codex() -> Value {
    json!({ "id": "", "name": "Codex", "kind": "codex", "command": "/bin/codex", "env": [], "args": "" })
}

impl World {
    fn new() -> World {
        World {
            waits: true,
            you: "Ada".into(),
            claude: true,
            listed: vec![],
            found: vec![codex()],
            account: Some("ada".into()),
            guess: Some(CODE.into()),
            folders: BTreeMap::from([
                (CODE.to_string(), scan(CODE, vec![repo(CODE, "api", Some("groene-fiets"), 5), repo(CODE, "old-site", Some("groene-fiets"), 400), repo(CODE, "sandbox", None, 9),
                    repo(CODE, "webshop", Some("groene-fiets"), 2)], &[])),
                (WORK.to_string(), scan(WORK, vec![repo(WORK, "portal", Some("kade-logistics"), 1)], &[])),
            ]),
            refused: BTreeMap::new(),
            servers: vec![server("user:figma", "figma", None, false), server("user:linear", "linear", Some("linear"), false), server("user:sentry", "sentry", None, true)],
            have: vec!["linear".into(), "sentry".into()],
            clients: vec![],
            projects: vec![],
            teams: vec![],
            chat: Some("demo-chat-terminal".into()),
            fails_once: None,
            calls: vec![],
            late: false,
            waiting: vec![],
        }
    }

    fn listed(&self) -> Value {
        let path = self.claude.then_some("/home/ada/.local/bin/claude");
        let mut list = vec![json!({ "id": "claude_code", "name": "Claude Code", "kind": "claude_code", "command": "claude", "env": [], "args": "", "path": path,
            "problem": if self.claude { None } else { Some("claude isn't on your login shell's PATH") } })];
        list.extend(self.listed.iter().cloned());
        Value::Array(list)
    }

    fn fails(&mut self, what: &str) -> Option<Answer<Value>> {
        let (name, why) = self.fails_once.clone().filter(|(name, _)| name == what)?;
        self.fails_once = None;
        let _ = name;
        Some(Err(SourceError(why)))
    }

    /// What Hersir answers; None: the demo data does.
    fn answer(&mut self, cmd: &str, args: &Value) -> Option<Answer<Value>> {
        self.calls.push((cmd.into(), args.clone()));
        if let Some(refused) = self.fails(cmd) {
            return Some(refused);
        }
        Some(Ok(match cmd {
            "onboarding_pending" => json!(self.waits),
            "list_users" => {
                let mut users = DemoSource::at(NOW).call("list_users", json!({})).unwrap();
                let you = demo_json("you_id");
                for u in users.as_array_mut().unwrap().iter_mut().filter(|u| u["id"] == you) {
                    u["name"] = json!(self.you);
                }
                users
            }
            "find_clis" => json!(self.found),
            "list_clis" => self.listed(),
            "save_clis" => {
                self.listed = args["clis"].as_array().unwrap().iter().map(|c| {
                    let mut c = c.clone();
                    let id = c["id"].as_str().filter(|id| !id.is_empty()).map(str::to_string).unwrap_or(format!("cli-{}", c["name"].as_str().unwrap().to_lowercase()));
                    c["id"] = json!(id);
                    c["path"] = c["command"].clone();
                    c["problem"] = Value::Null;
                    c
                }).collect();
                self.found.clear();
                self.listed()
            }
            "github_status" => json!({ "installed": true, "account": self.account }),
            "projects_folder_guess" => json!(self.guess),
            "scan_projects_folder" => {
                let folder = args["folder"].as_str().unwrap();
                let mut found = self.folders.get(folder).cloned().unwrap_or_else(|| scan(folder, vec![], &[&format!("There is no folder at {folder}.")]));
                for r in found["repos"].as_array_mut().unwrap() {
                    if let Some(p) = self.projects.iter().find(|p| p["repoPath"] == r["path"]) {
                        r["project"] = p["name"].clone();
                    }
                }
                found
            }
            "check_agent_folders" => json!(args["folders"].as_array().unwrap().iter()
                .map(|f| json!({ "path": f["path"], "error": self.refused.get(f["path"].as_str().unwrap()), "warning": null })).collect::<Vec<_>>()),
            "team_templates" => json!([{ "key": "agency", "name": "Agency", "description": "Client work, with a design step." },
                { "key": "software", "name": "Software team", "description": "The five agents a new install gets." }]),
            "preview_team_template" => {
                let (name, agents) = if args["source"]["builtin"] == "agency" { ("Agency", vec!["Chief", "Design Agent", "Builder"]) } else { ("Software team", vec!["Chief", "Backend Agent", "QA Agent"]) };
                let agents: Vec<Value> = agents.iter().map(|a| json!({ "name": a, "fileName": a, "role": "x", "cliName": "Claude Code", "model": null, "effort": null,
                    "permissionMode": "acceptEdits", "extraTools": [], "missingServers": [], "active": true })).collect();
                json!({ "teamName": name, "columns": [], "agents": agents, "labelsAdded": [], "notes": [] })
            }
            "import_team_template" => {
                let id = format!("team-{}", self.teams.len() + 2);
                self.teams.push((id.clone(), args["name"].as_str().unwrap().into()));
                json!(id)
            }
            "scan_claude_code_mcp" => json!({ "servers": self.servers, "problems": [] }),
            "list_mcp_servers" => json!(self.have.iter().map(|n| json!({ "id": n, "name": n })).collect::<Vec<_>>()),
            "import_mcp_servers" => {
                let names: Vec<String> = args["picks"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap().to_string()).collect();
                self.have.extend(names.clone());
                json!(names.iter().map(|n| json!({ "id": n, "name": n })).collect::<Vec<_>>())
            }
            "list_clients" => json!(self.clients.iter().map(|(id, name)| json!({ "id": id, "name": name })).collect::<Vec<_>>()),
            "save_client" => {
                let id = format!("client-{}", self.clients.len() + 1);
                self.clients.push((id.clone(), args["input"]["name"].as_str().unwrap().into()));
                json!(id)
            }
            "list_projects" => {
                // the demo's first project as the shape of one, with what was saved
                let shape = demo_json("list_projects")[0].clone();
                json!(self.projects.iter().enumerate().map(|(i, p)| {
                    let mut out = shape.clone();
                    out["id"] = json!(format!("project-{}", i + 1));
                    for k in ["name", "key", "repoPath", "repoUrl", "clientId"] {
                        out[k] = p[k].clone();
                    }
                    out
                }).collect::<Vec<_>>())
            }
            "save_project" => {
                let name = args["input"]["name"].as_str().unwrap().to_string();
                if let Some(refused) = self.fails(&name) {
                    return Some(refused);
                }
                self.projects.push(args["input"].clone());
                json!(format!("project-{}", self.projects.len()))
            }
            "finish_onboarding" => {
                if !self.waits {
                    return Some(Err(SourceError("Nothing to set up".into())));
                }
                self.waits = false;
                json!(self.chat)
            }
            "skip_onboarding" => {
                self.waits = false;
                Value::Null
            }
            _ => return None,
        }))
    }
}

#[derive(Clone)]
struct Hersir(Arc<Mutex<World>>);

struct WorldSource(Hersir, DemoSource);

impl Source for WorldSource {
    fn call(&self, cmd: &str, args: Value) -> Answer<Value> {
        let answer = self.0.w().answer(cmd, &args);
        answer.unwrap_or_else(|| self.1.call(cmd, args))
    }

    fn start(&self, cmd: &str, args: Value) -> Pending {
        if self.0.w().late {
            let (tx, rx) = channel();
            self.0.w().waiting.push((cmd.into(), args, tx));
            return Pending::new(rx);
        }
        Pending::ready(self.call(cmd, args))
    }

    fn connection(&self) -> Connection {
        Connection { text: "Test data".into(), problem: false }
    }
}

impl Hersir {
    fn w(&self) -> MutexGuard<'_, World> {
        self.0.lock().unwrap()
    }

    /// Answers the waiting calls of `cmd` now.
    fn let_go(&self, cmd: &str) -> usize {
        let mut w = self.w();
        let (go, stay): (Vec<_>, Vec<_>) = std::mem::take(&mut w.waiting).into_iter().partition(|(c, ..)| c == cmd);
        w.waiting = stay;
        let n = go.len();
        for (cmd, args, tx) in go {
            let answer = w.answer(&cmd, &args).unwrap();
            let _ = tx.send(answer);
        }
        n
    }

    fn of(&self, cmd: &str) -> Vec<Value> {
        self.w().calls.iter().filter(|(c, _)| c == cmd).map(|(_, a)| a.clone()).collect()
    }

    fn times(&self, cmd: &str) -> usize {
        self.of(cmd).len()
    }

    /// The writes since `from` calls, by command, in order.
    fn writes(&self, from: usize) -> Vec<String> {
        const WRITES: &[&str] = &["save_clis", "import_team_template", "save_client", "save_project", "import_mcp_servers", "finish_onboarding", "skip_onboarding"];
        self.w().calls[from..].iter().filter(|(c, _)| WRITES.contains(&c.as_str())).map(|(c, _)| c.clone()).collect()
    }

    fn finished(&self) -> Value {
        let all = self.of("finish_onboarding");
        assert_eq!(all.len(), 1, "finished once");
        all[0]["input"].clone()
    }
}

// ---- helpers ----

/// hersir-tui as it starts on this world: the setup offered, everything it looks up answered.
fn opened(w: u16, h: u16, set: impl FnOnce(&mut World)) -> (Screen, Hersir) {
    let (mut s, hersir) = started(w, h, set);
    settle(&mut s);
    (s, hersir)
}

/// The same, without waiting for what it looks up.
fn started(w: u16, h: u16, set: impl FnOnce(&mut World)) -> (Screen, Hersir) {
    let mut world = World::new();
    set(&mut world);
    let hersir = Hersir(Arc::new(Mutex::new(world)));
    let mut s = Screen::with(Box::new(WorldSource(hersir.clone(), DemoSource::at(NOW))), no_color(), w, h);
    s.app.offer_setup();
    s.app.data.now = NOW;
    s.draw();
    (s, hersir)
}

/// Ticks until nothing is busy, as the program does between two draws.
fn settle(s: &mut Screen) {
    for _ in 0..5000 {
        if !s.app.busy() {
            break;
        }
        s.app.tick();
        s.app.data.now = NOW;
    }
    s.app.data.now = NOW;
    s.draw();
}

/// Keys, what they look up or make done after each.
fn keys(s: &mut Screen, names: &str) {
    for k in names.split_whitespace() {
        s.keys(k);
        settle(s);
    }
}

/// Every word on the screen, without its boxes: a sentence that wraps reads as one.
fn words(s: &Screen) -> String {
    s.rows().join(" ").replace(['│', '┌', '┐', '└', '┘', '─'], " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

#[track_caller]
fn says(s: &Screen, sentence: &str) {
    let sentence = sentence.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(words(s).contains(&sentence), "{sentence:?} should show:\n{}", s.text());
}

#[track_caller]
fn at_question(s: &Screen, n: usize, of: usize, label: &str) {
    s.assert_shows(&format!("Welcome to Hersir {n} of {of}"));
    s.assert_shows(label);
}

/// Types over a line of text.
fn retype(s: &mut Screen, text: &str) {
    for _ in 0..80 {
        // Backspace on an empty answer goes back a question: stop there
        if s.row(s.height() - 1).trim_end().ends_with("Projects folder") || s.row(s.height() - 1).trim_end().ends_with("Your name") {
            break;
        }
        s.keys("Backspace");
    }
    s.typed(text);
}

/// In a list: types to find the row and presses Enter on it.
fn pick(s: &mut Screen, text: &str) {
    s.typed(text);
    settle(s);
    keys(s, "Enter");
}

/// In a list of several: ticks (or unticks) this row, then goes up to `Done`.
fn tick(s: &mut Screen, text: &str) {
    pick(s, text);
    for _ in 0..60 {
        s.keys("Up");
    }
}

/// From the first question to the summary with Enter.
fn to_summary(s: &mut Screen) {
    for _ in 0..8 {
        if s.shows("closes the setup · ↓ changes an answer") {
            return;
        }
        keys(s, "Enter");
    }
    panic!("no summary:\n{}", s.text());
}

/// The summary's first message, whole: drawn on a screen tall enough, each line of it as sent unless it wraps.
fn message_shown(s: &mut Screen) -> String {
    let (w, h) = (s.width(), s.height());
    s.resize(400, 80);
    let rows = s.rows();
    let at = rows.iter().position(|r| r.contains("Your first message to the Chief:")).unwrap_or_else(|| panic!("the message:\n{}", s.text()));
    let end = at + rows[at..].iter().position(|r| r.starts_with('└')).unwrap();
    let text = rows[at + 1..end].iter().map(|r| r.trim_matches(['│', ' '])).collect::<Vec<_>>().join("\n");
    s.resize(w, h);
    text.trim_end().to_string()
}

fn saved(h: &Hersir) -> Vec<(String, String, Value, String, Value, Value)> {
    h.of("save_project").into_iter().map(|a| {
        assert_eq!(a["id"], Value::Null);
        let p = &a["input"];
        let t = |k: &str| p[k].as_str().unwrap().to_string();
        (t("name"), t("key"), p["clientId"].clone(), t("repoPath"), p["repoUrl"].clone(), p["teamId"].clone())
    }).collect()
}

// ---- Enter all the way ----

/// The window's test "makes the clients and projects, and opens the Chief's chat with the message the last step showed",
/// in the terminal and at 80 by 24: Enter at each question and at Start.
#[test]
fn enter_all_the_way_makes_what_the_window_makes_and_opens_the_chiefs_chat() {
    let (mut s, h) = opened(80, 24, |_| {});
    let before = h.w().calls.len();
    at_question(&s, 1, 6, "Your name Ada");
    snapshot("setup_name_80", &s.text());
    says(&s, "Found on this computer: Claude Code · Codex");
    says(&s, "GitHub: ada");
    says(&s, "Have a backup in Hersir Cloud? Restore it in the window: hersir --window.");
    keys(&mut s, "Enter");
    at_question(&s, 2, 6, &format!("Projects folder {CODE}"));
    says(&s, "4 repositories");
    snapshot("setup_folder_80", &s.text());
    keys(&mut s, "Enter");
    at_question(&s, 3, 6, "Repositories");
    s.assert_shows("Done: 3 projects for 1 client");
    s.assert_shows("✓ webshop   Groene Fiets   Laravel · 2d ago");
    s.assert_shows("  old-site  Groene Fiets   Laravel · 400d ago");
    s.assert_shows("✓ sandbox   your own work  Laravel · 9d ago");
    snapshot("setup_repositories_80", &s.text());
    // the window's order: newest first in a group, your own work last
    let order: Vec<u16> = ["webshop ", "api ", "old-site ", "sandbox "].iter().map(|n| s.find(n).unwrap().1).collect();
    assert!(order.is_sorted(), "{order:?}");
    keys(&mut s, "Enter");
    at_question(&s, 4, 6, "Team");
    s.assert_shows("Chief, Backend, QA");
    assert!(s.find("Software team").unwrap().1 < s.find("Agency").unwrap().1, "the Software team first");
    snapshot("setup_team_80", &s.text());
    keys(&mut s, "Enter");
    at_question(&s, 5, 6, "What your agents may do");
    for (title, line) in [("Careful", "Agents edit files and run the commands of their role."), ("Balanced", "The Chief may also read everything in /home/ada/code."), ("Full speed", "Agents on Claude Code also run commands without asking.")] {
        s.assert_shows(title);
        says(&s, line);
    }
    snapshot("setup_access_80", &s.text());
    keys(&mut s, "Enter");
    at_question(&s, 6, 6, "Tools from Claude Code");
    s.assert_shows("Done: none");
    s.assert_shows("figma     Claude Code · https://mcp.figma.com/mcp");
    s.assert_shows("linear-2  linear in Claude Code · https://mcp.linear.com/mcp");
    s.assert_hides("sentry");
    snapshot("setup_tools_80", &s.text());
    assert!(h.writes(before).is_empty(), "nothing is made before Start: {:?}", h.writes(before));
    keys(&mut s, "Enter");
    // the summary
    for row in ["Start with the Chief", "Your name                Ada", "Projects folder          /home/ada/code", "Repositories             3 projects for 1 client",
        "Team                     Software team", "What your agents may do  Careful", "Tools from Claude Code   None"] {
        s.assert_shows(row);
    }
    snapshot("setup_summary_80", &s.text());
    let message = message_shown(&mut s);
    assert_eq!(h.writes(before).len(), 0);
    keys(&mut s, "Enter");
    // what it made, in the window's order
    assert_eq!(h.writes(before), ["save_clis", "save_client", "save_project", "save_project", "save_project", "finish_onboarding"]);
    assert_eq!(h.of("save_clis")[0], json!({ "clis": [codex()] }));
    assert_eq!(h.w().clients, [("client-1".to_string(), "Groene Fiets".to_string())]);
    let client = json!("client-1");
    let url = |n: &str| json!(format!("https://github.com/groene-fiets/{n}"));
    assert_eq!(saved(&h), [
        ("webshop".into(), "WEBS".into(), client.clone(), format!("{CODE}/webshop"), url("webshop"), Value::Null),
        ("api".into(), "API".into(), client, format!("{CODE}/api"), url("api"), Value::Null),
        ("sandbox".into(), "SAND".into(), Value::Null, format!("{CODE}/sandbox"), Value::Null, Value::Null),
    ]);
    assert!(h.of("save_project").iter().all(|a| a["input"]["defaultBranch"] == "main"));
    let input = h.finished();
    let sent = input["firstMessage"].as_str().unwrap().to_string();
    assert_eq!(input, json!({ "youName": "Ada", "teamName": "Software team", "agentsCli": "claude_code", "chiefFolder": null, "autoMode": false, "firstMessage": sent }));
    assert_eq!(sent, message, "nothing is sent in your name unseen");
    assert!(sent.starts_with(&format!("Hi! I just installed Hersir. It added these projects from {CODE}:\n- webshop (WEBS), for Groene Fiets\n- api (API), for Groene Fiets\n- sandbox (SAND)\n\nPlease read")), "{sent}");
    // the chat it answered
    assert!(s.app.form.is_none());
    assert_eq!(s.view(), "chat", "{}", s.text());
    assert!(s.app.notice.is_none(), "{:?}", s.app.notice);
}

/// The summary at the other widths; on a low screen the message scrolls with PgDn and the wheel, to its last line.
#[test]
fn the_summary_reads_at_each_width_and_the_message_scrolls_to_its_end() {
    for (w, height) in [(160, 30), (120, 30), (60, 24)] {
        let (mut s, _) = opened(w, height, |_| {});
        to_summary(&mut s);
        snapshot(&format!("setup_summary_{w}"), &s.text());
    }
    let (mut s, h) = opened(80, 24, |w| {
        let repos = (0..30).map(|i| repo(CODE, &format!("repo-{i:02}"), Some("kade"), i + 1)).collect();
        w.folders.insert(CODE.into(), scan(CODE, repos, &[]));
    });
    to_summary(&mut s);
    s.assert_shows("- repo-00 (R0), for Kade");
    s.assert_hides("- and 10 more");
    let mut seen = s.text();
    for _ in 0..10 {
        s.keys("PgDn");
        seen += &s.text();
        s.assert_shows("Start with the Chief");
    }
    says(&s, "put those cards on the board.");
    s.assert_shows("PgUp: back up");
    let seen = seen.split_whitespace().collect::<Vec<_>>().join(" ");
    for part in ["- repo-19", "- and 10 more", "Please read each project's README and CLAUDE.md"] {
        assert!(seen.contains(part), "{part:?} was never on the screen");
    }
    for _ in 0..10 {
        s.keys("PgUp");
    }
    s.assert_shows("Hi! I just installed Hersir.");
    // scrolling sends nothing
    assert_eq!(h.times("finish_onboarding"), 0);
}

/// Every answer shows on the summary when the screen has the room, whatever stands under them: the short welcome, an error,
/// or an error alone (without Claude Code no message shows).
#[test]
fn the_summary_shows_every_answer_when_the_screen_has_room() {
    let mut wrong = vec![];
    for (w, height) in [(80, 24), (120, 30), (160, 40)] {
        for (claude, folder, fails) in [(true, false, false), (true, false, true), (true, true, true), (false, false, false), (false, true, true), (false, true, false)] {
            let (mut s, _) = opened(w, height, |x| {
                x.claude = claude;
                if !folder {
                    x.guess = None;
                }
                if fails {
                    x.fails_once = Some(("save_clis".into(), "the disk is full".into()));
                }
            });
            to_summary(&mut s);
            if fails {
                keys(&mut s, "Enter");
                says(&s, "the disk is full");
            }
            let mut want = vec!["Your name ", "Projects folder ", "Team ", "What your agents may do ", "Tools from Claude Code "];
            if folder {
                want.push("Repositories ");
            }
            let missing: Vec<&str> = want.into_iter().filter(|label| !s.shows(&format!("│ {label}"))).collect();
            if !missing.is_empty() {
                wrong.push(format!("{w}x{height} (Claude Code {claude}, a folder {folder}, an error {fails}): {missing:?} don't show\n{}", s.text()));
            }
            // and no line is kept for text that isn't there: the box ends right under its last line
            let rows = s.rows();
            let end = rows.iter().rposition(|r| r.starts_with('└')).unwrap();
            if rows[end - 1].trim_matches(['│', ' ']).is_empty() {
                wrong.push(format!("{w}x{height} (Claude Code {claude}, a folder {folder}, an error {fails}): an empty line at the end\n{}", s.text()));
            }
        }
    }
    assert!(wrong.is_empty(), "{} screens:\n{}", wrong.len(), wrong.join("\n"));
}

/// On a low screen the answers and the text share the room: the text keeps 4 lines, the answers scroll with the arrows and
/// the message with PgDn, each to its end.
#[test]
fn on_a_low_screen_the_message_keeps_four_lines_and_both_scroll_to_their_end() {
    let (mut s, h) = opened(80, 14, |_| {});
    to_summary(&mut s);
    let under = |s: &Screen| -> Vec<String> {
        let rows = s.rows();
        let gap = rows.iter().position(|r| r.starts_with('│') && r.trim_matches(['│', ' ']).is_empty()).unwrap_or_else(|| panic!("no gap:\n{}", s.text()));
        let end = rows.iter().rposition(|r| r.starts_with('└')).unwrap();
        rows[gap + 1..end].iter().map(|r| r.trim_matches(['│', ' ']).to_string()).collect()
    };
    let first = under(&s);
    assert_eq!(first.len(), 4, "{}", s.text());
    assert_eq!(first[0], "Your first message to the Chief:");
    s.assert_shows("Start with the Chief");
    s.assert_hides("│ Tools from Claude Code ");
    s.assert_shows("PgDn: ");

    // Down to the last answer: the first rows make way, the text stays where it is
    for _ in 0..6 {
        s.keys("Down");
    }
    s.assert_shows("│ Tools from Claude Code ");
    s.assert_hides("Start with the Chief");
    assert_eq!(under(&s), first, "{}", s.text());
    for _ in 0..6 {
        s.keys("Up");
    }
    s.assert_shows("Start with the Chief");

    // the message to its last line and back
    for _ in 0..10 {
        s.keys("PgDn");
    }
    s.assert_shows("those cards on the board.");
    s.assert_shows("PgUp: back up");
    assert_eq!(under(&s).len(), 4, "{}", s.text());
    for _ in 0..10 {
        s.keys("PgUp");
    }
    assert_eq!(under(&s), first);
    assert_eq!(h.times("finish_onboarding"), 0);
}

// ---- the answers ----

#[test]
fn your_name_is_needed_and_the_typed_one_is_saved() {
    let (mut s, h) = opened(80, 24, |w| w.you = String::new());
    keys(&mut s, "Enter");
    says(&s, "Type your name to continue.");
    at_question(&s, 1, 6, "Your name");
    s.typed("  Grace Hopper ");
    to_summary(&mut s);
    s.assert_shows("Your name                Grace Hopper");
    keys(&mut s, "Enter");
    assert_eq!(h.finished()["youName"], "Grace Hopper");
}

#[test]
fn a_repository_that_is_a_project_already_is_listed_last_and_cant_be_ticked() {
    let (mut s, h) = opened(80, 24, |w| {
        let mut repos = w.folders[CODE]["repos"].as_array().unwrap().clone();
        repos[3]["project"] = json!("The webshop");
        w.folders.insert(CODE.into(), scan(CODE, repos, &[]));
    });
    keys(&mut s, "Enter Enter");
    s.assert_shows("Done: 2 projects for 1 client");
    s.assert_shows("  webshop   Groene Fiets   Already a project: The webshop");
    pick(&mut s, "webshop");
    s.assert_hides("✓ webshop");
    for _ in 0..7 {
        s.keys("Backspace");
    }
    settle(&mut s);
    s.assert_shows("Done: 2 projects for 1 client");
    // untick api, tick old-site
    pick(&mut s, "api");
    settle(&mut s);
    s.assert_shows("Done: 1 project, your own work");
    tick(&mut s, "old-site");
    s.assert_shows("Done: 2 projects for 1 client");
    to_summary(&mut s);
    keys(&mut s, "Enter");
    assert_eq!(saved(&h).into_iter().map(|p| p.1).collect::<Vec<_>>(), ["OS", "SAND"]);
}

/// A team of its own, once, with the projects; a server ticked under the name it shows; Full speed with the folder to
/// read. One project is refused halfway: the setup says so and stays, and Start again makes nothing twice.
#[test]
fn another_team_and_a_start_that_fails_halfway_make_nothing_twice() {
    let (mut s, h) = opened(80, 24, |w| w.fails_once = Some(("sandbox".into(), "the disk is full".into())));
    keys(&mut s, "Enter Enter Enter");
    pick(&mut s, "Agency");
    at_question(&s, 5, 6, "What your agents may do");
    pick(&mut s, "Full");
    at_question(&s, 6, 6, "Tools from Claude Code");
    tick(&mut s, "linear");
    s.assert_shows("✓ linear-2");
    to_summary(&mut s);
    for row in ["Team                     Agency", "What your agents may do  Full speed", "Tools from Claude Code   linear-2"] {
        s.assert_shows(row);
    }
    let message = message_shown(&mut s);
    assert!(message.ends_with(&format!("You may read everything else in {CODE} too.")), "{message}");
    keys(&mut s, "Enter");
    says(&s, "sandbox couldn't be added: the disk is full");
    s.assert_shows("Start with the Chief");
    s.assert_shows("Repositories             3 projects for 1 client");
    assert_eq!(h.times("finish_onboarding"), 0);
    assert_eq!(message_shown(&mut s), message, "the message still names every project");
    let first = h.w().calls.len();
    keys(&mut s, "Enter");
    assert_eq!(h.writes(first), ["save_project", "import_mcp_servers", "finish_onboarding"]);
    assert_eq!(h.of("import_team_template"), [json!({ "source": { "builtin": "agency" }, "name": "Agency" })]);
    assert_eq!(h.w().teams.len(), 1);
    assert_eq!(h.w().clients.len(), 1);
    let keys_made: Vec<String> = h.w().projects.iter().map(|p| p["key"].as_str().unwrap().to_string()).collect();
    assert_eq!(keys_made, ["WEBS", "API", "SAND"]);
    assert!(h.w().projects.iter().all(|p| p["teamId"] == "team-2"));
    assert_eq!(h.of("import_mcp_servers"), [json!({ "picks": [{ "key": "user:linear", "name": "linear-2" }] })]);
    let input = h.finished();
    assert_eq!(input["chiefFolder"], CODE);
    assert_eq!(input["autoMode"], true);
    // the first team keeps its name
    let first_team = DemoSource::at(NOW).get_team(None).unwrap().name;
    assert_eq!(input["teamName"], json!(first_team));
    assert_eq!(input["firstMessage"], message);
}

/// The last step fails (after the servers): the next Start only finishes.
#[test]
fn when_the_last_step_fails_start_again_only_finishes() {
    let (mut s, h) = opened(80, 24, |w| w.fails_once = Some(("finish_onboarding".into(), "the database is locked".into())));
    keys(&mut s, "Enter Enter Enter Enter Enter");
    tick(&mut s, "figma");
    to_summary(&mut s);
    keys(&mut s, "Enter");
    says(&s, "the database is locked");
    let first = h.w().calls.len();
    keys(&mut s, "Enter");
    assert_eq!(h.writes(first), ["finish_onboarding"]);
    assert_eq!(h.of("import_mcp_servers").len(), 1);
    let sent = h.of("finish_onboarding")[1]["input"]["firstMessage"].as_str().unwrap().to_string();
    assert!(sent.contains("- webshop (WEBS), for Groene Fiets\n- api (API), for Groene Fiets\n- sandbox (SAND)\n"), "{sent}");
    assert_eq!(s.view(), "chat");
}

/// The team's import, the CLIs and the servers refused: each shows its sentence, and the next Start goes on from there.
#[test]
fn every_step_that_is_refused_says_why_and_the_setup_stays() {
    for step in ["save_clis", "import_team_template", "save_client", "import_mcp_servers", "onboarding_pending"] {
        let (mut s, h) = opened(80, 24, |_| {});
        keys(&mut s, "Enter Enter Enter");
        pick(&mut s, "Agency");
        keys(&mut s, "Enter");
        tick(&mut s, "figma");
        to_summary(&mut s);
        h.w().fails_once = Some((step.into(), format!("{step} was refused")));
        keys(&mut s, "Enter");
        let why = if step == "save_client" { "webshop couldn't be added: save_client was refused".to_string() } else { format!("{step} was refused") };
        says(&s, &why);
        assert!(s.app.form.is_some(), "{step}: it stays open");
        assert_eq!(h.times("finish_onboarding"), 0, "{step}");
        keys(&mut s, "Enter");
        let w = h.w();
        assert_eq!((w.teams.len(), w.clients.len(), w.projects.len()), (1, 1, 3), "{step}");
        assert_eq!(w.have, ["linear", "sentry", "figma"], "{step}");
        drop(w);
        assert_eq!(s.view(), "chat", "{step}");
    }
}

#[test]
fn balanced_gives_the_chief_the_folder_and_a_level_that_cant_be_picked_isnt_listed() {
    let (mut s, h) = opened(80, 24, |_| {});
    keys(&mut s, "Enter Enter Enter Enter");
    pick(&mut s, "Balanced");
    to_summary(&mut s);
    keys(&mut s, "Enter");
    let input = h.finished();
    assert_eq!((input["chiefFolder"].clone(), input["autoMode"].clone()), (json!(CODE), json!(false)));
    // the Chief may not read the folder: no Balanced; Full speed goes without it
    let (mut s, h) = opened(80, 24, |w| {
        w.refused.insert(CODE.into(), "that's your home folder: pick the folder the agent needs inside it".into());
    });
    keys(&mut s, "Enter Enter Enter Enter");
    s.assert_shows("Careful");
    s.assert_hides("Balanced");
    pick(&mut s, "Full");
    to_summary(&mut s);
    assert!(!message_shown(&mut s).contains("You may read"));
    keys(&mut s, "Enter");
    let input = h.finished();
    assert_eq!((input["chiefFolder"].clone(), input["autoMode"].clone()), (Value::Null, json!(true)));
    // no Claude Code: no Full speed
    let (mut s, _) = opened(80, 24, |w| w.claude = false);
    keys(&mut s, "Enter Enter Enter Enter");
    s.assert_shows("Balanced");
    s.assert_hides("Full speed");
    // neither: Careful alone
    let (mut s, _) = opened(80, 24, |w| {
        w.claude = false;
        w.guess = None;
    });
    keys(&mut s, "Enter Enter Enter");
    s.assert_shows("What your agents may do");
    s.assert_shows("Careful");
    s.assert_hides("Balanced");
    s.assert_hides("Full speed");
}

/// Without Claude Code: its link on the first question, "Add my projects", no message (none is sent), the agents on the
/// first CLI found, and the board with why there is no chat, which the next key takes away.
#[test]
fn without_claude_code_it_adds_the_projects_and_the_board_says_why_there_is_no_chat() {
    let (mut s, h) = opened(80, 24, |w| {
        w.claude = false;
        w.chat = None;
    });
    says(&s, "Claude Code isn't installed, and the Chief needs it: https://docs.claude.com/en/docs/claude-code");
    says(&s, "Found on this computer: Codex");
    snapshot("setup_name_no_claude_80", &s.text());
    to_summary(&mut s);
    s.assert_shows("Add my projects");
    s.assert_hides("Start with the Chief");
    s.assert_hides("first message");
    keys(&mut s, "Enter");
    assert_eq!(h.w().projects.len(), 3);
    assert_eq!(h.finished()["agentsCli"], "cli-codex");
    assert_eq!(s.view(), "board");
    says(&s, "There's no chat with the Chief yet: it needs Claude Code, which isn't installed. Once it is, the Chief's pane starts it.");
    snapshot("setup_no_chat_80", &s.text());
    s.keys("j");
    s.assert_hides("There's no chat");
    // with Claude Code the chat may not start either
    let (mut s, _) = opened(80, 24, |w| w.chat = None);
    to_summary(&mut s);
    keys(&mut s, "Enter");
    assert_eq!(s.view(), "board");
    says(&s, "The Chief's chat couldn't start. Ask in the Chief's pane instead.");
}

/// No folder, one that isn't there and one without repositories: each says so, Enter then goes on without projects, the
/// repositories aren't asked, and the welcome is what is shown and sent (None: Hersir's own WELCOME).
#[test]
fn without_repositories_it_says_so_and_goes_on_with_the_welcome() {
    let no_repos = "There are no git repositories in /home/ada/empty.";
    for (folder, why) in [("", "No folder. Enter goes on without projects."), ("/home/ada/nowhere", "There is no folder at /home/ada/nowhere."), ("/home/ada/empty", no_repos)] {
        let (mut s, h) = opened(80, 24, |w| {
            w.folders.insert("/home/ada/empty".into(), scan("/home/ada/empty", vec![], &[]));
        });
        keys(&mut s, "Enter");
        retype(&mut s, folder);
        if !folder.is_empty() {
            keys(&mut s, "Enter");
            // it stays to be read
            s.assert_shows(&format!("Projects folder {folder}"));
            says(&s, "Enter goes on without projects.");
        }
        says(&s, why);
        keys(&mut s, "Enter");
        at_question(&s, 3, 5, "Team");
        to_summary(&mut s);
        assert_eq!(message_shown(&mut s), WELCOME, "{folder}");
        s.assert_hides("Repositories ");
        keys(&mut s, "Enter");
        assert_eq!(h.times("save_project") + h.times("save_client"), 0);
        assert_eq!(h.finished()["firstMessage"], Value::Null);
        assert_eq!(s.view(), "chat");
    }
}

/// Nothing guessed: the question starts empty and Enter goes on; nothing ticked is also no projects.
#[test]
fn nothing_ticked_is_the_welcome_too() {
    let (mut s, h) = opened(80, 24, |w| {
        let repos = vec![repo(CODE, "old-a", None, 200), repo(CODE, "old-b", None, 300)];
        w.folders.insert(CODE.into(), scan(CODE, repos, &[]));
    });
    keys(&mut s, "Enter Enter");
    s.assert_shows("Done: No projects ticked");
    to_summary(&mut s);
    assert_eq!(message_shown(&mut s), WELCOME);
    keys(&mut s, "Enter");
    assert_eq!(h.finished()["firstMessage"], Value::Null);
    assert_eq!(h.times("save_project"), 0);
}

#[test]
fn another_folder_is_looked_in_and_tab_completes_it() {
    // a real folder for Tab, with what the world finds in it
    let dir = Folder::new("ga444-tab");
    std::fs::create_dir_all(dir.0.join("projects")).unwrap();
    let path = dir.0.join("projects").display().to_string();
    let (mut s, h) = opened(120, 30, |w| {
        w.folders.insert(path.clone(), scan(&path, vec![repo(&path, "portal", Some("kade"), 1)], &["2 folders couldn't be read."]));
    });
    keys(&mut s, "Enter");
    retype(&mut s, &dir.0.join("proj").display().to_string());
    says(&s, "Enter looks for the git repositories in it.");
    keys(&mut s, "Tab");
    says(&s, "1 repository");
    says(&s, "2 folders couldn't be read.");
    keys(&mut s, "Enter");
    s.assert_shows("✓ portal");
    s.assert_hides("webshop");
    to_summary(&mut s);
    keys(&mut s, "Enter");
    // looked in once by Tab; Enter didn't look again
    assert_eq!(h.of("scan_projects_folder").iter().filter(|a| a["folder"].as_str().unwrap().contains("ga444-tab")).count(), 1);
    assert_eq!(saved(&h).iter().map(|p| p.1.as_str()).collect::<Vec<_>>(), ["PORT"]);
}

/// Servers Hersir has already aren't listed, and without any other the question isn't asked.
#[test]
fn without_new_servers_in_claude_code_that_question_isnt_asked() {
    let (mut s, h) = opened(80, 24, |w| w.servers.retain(|s| s["already"] == true));
    at_question(&s, 1, 5, "Your name");
    to_summary(&mut s);
    s.assert_hides("Tools from Claude Code");
    keys(&mut s, "Enter");
    assert_eq!(h.times("import_mcp_servers"), 0);
    h.finished();
}

/// From the summary: an answer changed there comes back to it; another folder asks its repositories first.
#[test]
fn an_answer_changed_from_the_summary_and_another_folder_asks_its_repositories() {
    let (mut s, h) = opened(80, 24, |_| {});
    to_summary(&mut s);
    keys(&mut s, "Down Enter");
    s.typed(" Byron");
    keys(&mut s, "Enter");
    s.assert_shows("Your name                Ada Byron");
    // Esc there goes back to the summary, with the answer as it was
    keys(&mut s, "Down Enter");
    s.typed("xx");
    keys(&mut s, "Esc");
    s.assert_shows("Your name                Ada Byron");
    keys(&mut s, "Down Down Enter");
    retype(&mut s, WORK);
    keys(&mut s, "Enter");
    s.assert_shows("✓ portal");
    s.assert_shows("Done: 1 project for 1 client");
    keys(&mut s, "Enter");
    s.assert_shows("Repositories             1 project for 1 client");
    assert!(message_shown(&mut s).contains(&format!("from {WORK}:\n- portal (PORT), for Kade Logistics\n")));
    keys(&mut s, "Enter");
    assert_eq!(saved(&h).iter().map(|p| p.0.as_str()).collect::<Vec<_>>(), ["portal"]);
    assert_eq!(h.finished()["youName"], "Ada Byron");
}

/// A client there is already (in any case) gets the projects; a project the window made meanwhile isn't made again.
#[test]
fn what_is_there_by_now_isnt_made_again() {
    let (mut s, h) = opened(80, 24, |w| w.clients.push(("client-9".into(), "groene fiets".into())));
    to_summary(&mut s);
    h.w().projects.push(json!({ "name": "API", "key": "API", "repoPath": format!("{CODE}/api"), "repoUrl": null, "clientId": null }));
    keys(&mut s, "Enter");
    assert_eq!(h.times("save_client"), 0);
    assert_eq!(saved(&h).iter().map(|p| (p.0.as_str(), p.2.clone())).collect::<Vec<_>>(), [("webshop", json!("client-9")), ("sandbox", Value::Null)]);
}

// ---- Start, step by step ----

/// 50 repositories: a step at a time, the bottom line says which one, the screen draws and no key changes anything.
#[test]
fn with_fifty_repositories_it_says_which_one_it_adds_and_no_key_changes_anything() {
    let (mut s, h) = opened(80, 24, |w| {
        let repos = (0..50).map(|i| repo(CODE, &format!("repo-{i:02}"), Some("kade"), i + 1)).collect();
        w.folders.insert(CODE.into(), scan(CODE, repos, &[]));
    });
    to_summary(&mut s);
    s.assert_shows("50 projects for 1 client");
    s.keys("Enter");
    let mut said = vec![];
    for key in ["Esc", "", "Enter", "Down", "q", ""].iter().cycle().take(1000) {
        let bottom = s.row(s.height() - 1).trim().to_string();
        if said.last() != Some(&bottom) {
            said.push(bottom);
        }
        // a key while it makes them, or the program's own turn
        if key.is_empty() {
            s.app.tick();
        } else {
            s.keys(key);
        }
        if s.app.form.is_none() {
            break;
        }
        s.draw();
    }
    assert!(s.app.form.is_none(), "it ended: {said:?}");
    assert!(!s.app.quit);
    assert_eq!(said[0], "Starting…");
    for i in 0..50 {
        assert!(said.contains(&format!("Adding repo-{i:02}, {} of 50", i + 1)), "{i}: {said:?}");
    }
    assert_eq!(said.last().unwrap(), "Starting the Chief's chat");
    assert_eq!(h.w().projects.len(), 50);
    let mut made: Vec<String> = h.w().projects.iter().map(|p| p["key"].as_str().unwrap().to_string()).collect();
    made.sort();
    made.dedup();
    assert_eq!(made.len(), 50, "a key each");
    assert_eq!(h.times("finish_onboarding"), 1);
}

/// Finished in the window meanwhile: Start makes nothing, closes and says so.
#[test]
fn start_after_the_window_finished_makes_nothing() {
    let (mut s, h) = opened(80, 24, |_| {});
    to_summary(&mut s);
    h.w().waits = false;
    let before = h.w().calls.len();
    keys(&mut s, "Enter");
    assert!(h.writes(before).is_empty(), "{:?}", h.writes(before));
    assert!(s.app.form.is_none());
    says(&s, ALREADY);
    assert_eq!(s.view(), "board");
}

/// Answers that come late: the screen draws and takes keys meanwhile; Enter waits and goes on by itself once they are
/// there, and a key typed while it waits takes that back.
#[test]
fn while_it_looks_things_up_the_screen_draws_and_enter_waits_for_it() {
    let (mut s, h) = started(80, 24, |_| {});
    // nothing was looked up yet: the question is there at once
    s.assert_shows("Your name Ada");
    says(&s, "Looking for coding CLIs and projects on this computer…");
    h.w().late = true;
    let turn = |s: &mut Screen| {
        for _ in 0..20 {
            s.app.tick();
        }
        s.app.data.now = NOW;
        s.draw();
    };
    s.keys("Enter");
    turn(&mut s);
    s.assert_shows("Your name Ada");
    s.typed("x");
    turn(&mut s);
    s.assert_shows("Your name Adax");
    // everything but the folder's scan, in any order
    for _ in 0..10 {
        for cmd in ["find_clis", "list_clis", "github_status", "projects_folder_guess", "team_templates", "preview_team_template", "scan_claude_code_mcp", "list_mcp_servers"] {
            h.let_go(cmd);
            turn(&mut s);
        }
    }
    s.assert_shows("Your name Adax");
    says(&s, "Looking for coding CLIs and projects");
    // Enter waits for the folder, then goes on by itself
    s.keys("Enter");
    turn(&mut s);
    s.assert_shows("Your name Adax");
    h.let_go("scan_projects_folder");
    turn(&mut s);
    h.let_go("check_agent_folders");
    turn(&mut s);
    at_question(&s, 2, 6, &format!("Projects folder {CODE}"));
    // a folder typed: Enter looks, says so, and another key keeps the question
    retype(&mut s, WORK);
    s.keys("Enter");
    turn(&mut s);
    says(&s, "Looking for repositories…");
    s.assert_shows(&format!("Projects folder {WORK}"));
    h.let_go("scan_projects_folder");
    turn(&mut s);
    h.let_go("check_agent_folders");
    turn(&mut s);
    s.assert_shows("✓ portal");
}

/// github_status that never answers holds Enter up for 4 seconds at most.
#[test]
fn github_that_never_answers_holds_the_first_question_up_for_a_moment_only() {
    let (mut s, h) = started(80, 24, |_| {});
    h.w().late = true;
    let turn = |s: &mut Screen| {
        for cmd in ["find_clis", "list_clis", "projects_folder_guess", "team_templates", "preview_team_template", "scan_claude_code_mcp", "list_mcp_servers", "scan_projects_folder", "check_agent_folders"] {
            h.let_go(cmd);
            s.app.tick();
        }
        s.draw();
    };
    for _ in 0..20 {
        turn(&mut s);
    }
    let start = Instant::now();
    s.keys("Enter");
    turn(&mut s);
    says(&s, "Asking gh for your GitHub account…");
    s.assert_shows("Your name Ada");
    while s.shows("Your name Ada") {
        assert!(start.elapsed().as_secs() < 8, "it still waits:\n{}", s.text());
        std::thread::sleep(Duration::from_millis(20));
        turn(&mut s);
    }
    assert!(start.elapsed().as_secs_f32() > 3.5, "{:?}", start.elapsed());
    s.assert_shows("Projects folder /home/ada/code");
}

// ---- opening, closing and skipping ----

#[test]
fn esc_makes_nothing_says_how_to_come_back_and_the_next_start_asks_again() {
    let (mut s, h) = opened(80, 24, |_| {});
    let before = h.w().calls.len();
    keys(&mut s, "Esc");
    assert!(s.app.form.is_none());
    says(&s, CLOSED);
    snapshot("setup_closed_80", &s.text());
    s.keys("j");
    s.assert_hides("Setup closed.");
    // on the summary too
    s.app.offer_setup();
    settle(&mut s);
    to_summary(&mut s);
    keys(&mut s, "Esc");
    assert!(s.app.form.is_none());
    says(&s, CLOSED);
    assert!(h.writes(before).is_empty(), "{:?}", h.writes(before));
    assert!(h.w().waits);
    // the next hersir
    s.app.offer_setup();
    settle(&mut s);
    at_question(&s, 1, 6, "Your name Ada");
    // on a later question Esc goes back one, and Backspace on an empty answer too
    keys(&mut s, "Enter Enter Enter Esc");
    at_question(&s, 3, 6, "Repositories");
    keys(&mut s, "Backspace");
    at_question(&s, 2, 6, "Projects folder");
    keys(&mut s, "Esc");
    at_question(&s, 1, 6, "Your name");
    keys(&mut s, "Esc");
    assert!(s.app.form.is_none());
}

fn run(s: &mut Screen, line: &str) {
    s.keys(">").typed(line);
    settle(s);
    keys(s, "Enter");
}

#[test]
fn gt_setup_opens_it_gt_setup_skip_ends_it_and_both_say_when_it_is_done() {
    let (mut s, h) = opened(80, 24, |_| {});
    keys(&mut s, "Esc");
    run(&mut s, "setup");
    at_question(&s, 1, 6, "Your name Ada");
    keys(&mut s, "Esc");
    run(&mut s, "setup skip");
    assert_eq!(h.times("skip_onboarding"), 1);
    assert!(!h.w().waits);
    says(&s, "Setup skipped.");
    assert!(s.app.form.is_none());
    for line in ["setup", "setup skip"] {
        s.keys("j");
        s.assert_hides(ALREADY);
        run(&mut s, line);
        assert!(s.app.form.is_none(), ">{line}");
        says(&s, ALREADY);
    }
    assert_eq!(h.times("skip_onboarding"), 1, "once is enough");
    // and no next start asks
    s.app.offer_setup();
    assert!(s.app.form.is_none());
    // a Hersir that refuses says why
    let (mut s, h) = opened(80, 24, |_| {});
    keys(&mut s, "Esc");
    h.w().fails_once = Some(("skip_onboarding".into(), "the database is locked".into()));
    run(&mut s, "setup skip");
    says(&s, "the database is locked");
    assert!(h.w().waits);
}

#[test]
fn a_hersir_that_is_set_up_or_cant_say_never_shows_it() {
    let (s, h) = opened(80, 24, |w| w.waits = false);
    assert!(s.app.form.is_none());
    s.assert_hides("Welcome to Hersir");
    s.assert_hides(ALREADY);
    assert_eq!(h.times("find_clis"), 0, "and looks nothing up");
    let (s, _) = opened(80, 24, |w| w.fails_once = Some(("onboarding_pending".into(), "Hersir isn't connected.".into())));
    assert!(s.app.form.is_none());
    s.assert_hides("isn't connected");
    // the demo is set up
    let mut s = Screen::new(80, 24);
    s.app.offer_setup();
    s.draw();
    assert!(s.app.form.is_none());
    run(&mut s, "setup");
    says(&s, ALREADY);
}

#[test]
fn both_commands_are_in_the_keys_list_and_the_docs() {
    let mut s = Screen::new(160, 120);
    s.keys("?");
    let mut all = s.text();
    for _ in 0..4 {
        s.keys("PgDn");
        all += &s.text();
    }
    for (command, what) in [(">setup ", "The first-time setup: your name, projects and team"), (">setup skip ", "Leave the first-time setup for good")] {
        let words = all.replace('│', " ").split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(words.contains(&format!("{} {}", command.trim(), what)), "{command} in ?:\n{all}");
    }
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    for (doc, parts) in [("docs/install.md", &[">setup", ">setup skip", "hersir --window"][..]), ("docs/features/terminal-app.md", &[">setup", ">setup skip", "hersir --window"]),
        ("design/terminal.md", &["| `>setup` |", "| `>setup skip` |", "### The first-time setup"])] {
        let text = std::fs::read_to_string(format!("{root}/{doc}")).unwrap();
        for part in parts {
            assert!(text.contains(part), "{part} in {doc}");
        }
    }
}

// ---- the program's own source, over Hersir's socket ----

/// A fake Hersir whose setup waits, with one repository to add.
fn waiting_hersir() -> FakeHersir {
    let fake = FakeHersir::start();
    let w = World::new();
    for (cmd, answer) in [
        ("onboarding_pending", json!(true)), ("find_clis", json!([])), ("list_clis", w.listed()), ("github_status", json!({ "installed": false })),
        ("projects_folder_guess", json!(CODE)), ("scan_projects_folder", scan(CODE, vec![repo(CODE, "webshop", None, 2)], &[])),
        ("check_agent_folders", json!([{ "path": CODE, "error": null, "warning": null }])), ("team_templates", json!([])),
        ("scan_claude_code_mcp", json!({ "servers": [], "problems": [] })), ("save_project", json!("project-1")), ("finish_onboarding", json!("demo-chat-terminal")),
        ("skip_onboarding", Value::Null),
    ] {
        fake.answer(cmd, answer);
    }
    fake
}

/// A Hersir that takes long over each answer: every turn of the program between two draws stays short, the bottom line
/// says what it does, and the chat opens at the end.
#[test]
fn over_the_socket_a_slow_start_never_holds_up_the_screen() {
    let fake = waiting_hersir();
    let (mut s, _rx) = crate::live::screen(&fake, 80, 24);
    s.app.offer_setup();
    for cmd in ["find_clis", "save_project", "finish_onboarding"] {
        fake.delay(cmd, Duration::from_millis(700));
    }
    let mut slowest = Duration::ZERO;
    let mut turn = |s: &mut Screen| {
        let start = Instant::now();
        s.app.tick();
        s.draw();
        slowest = slowest.max(start.elapsed());
        std::thread::sleep(Duration::from_millis(5));
    };
    let start = Instant::now();
    let mut seen: Vec<String> = vec![];
    while s.app.form.is_some() {
        assert!(start.elapsed() < Duration::from_secs(20), "{seen:?}\n{}", s.text());
        // Enter at each question once it is there, and once at Start
        let bottom = s.row(s.height() - 1).trim().to_string();
        if seen.last() != Some(&bottom) {
            seen.push(bottom.clone());
            if !bottom.starts_with("Adding") && !bottom.starts_with("Starting") {
                s.keys("Enter");
            }
        }
        turn(&mut s);
    }
    assert!(seen.iter().any(|b| b == "Adding webshop, 1 of 1"), "{seen:?}");
    assert!(seen.iter().any(|b| b == "Starting the Chief's chat"), "{seen:?}");
    assert!(start.elapsed() > Duration::from_millis(2000), "the answers were slow");
    assert!(slowest < Duration::from_millis(500), "a turn took {slowest:?}");
    let calls = fake.calls();
    let finished: Vec<&Value> = calls.iter().filter(|(c, _)| c == "finish_onboarding").map(|(_, a)| a).collect();
    assert_eq!(finished.len(), 1);
    assert_eq!(finished[0]["input"]["agentsCli"], "claude_code");
    assert_eq!(s.view(), "chat");
}

/// The program in a real terminal (util-linux's `script`, on Linux): `hersir-tui` opens the setup over the board, Ctrl+C
/// leaves it and the terminal; `hersir-tui chief` never asks whether it waits.
#[cfg(target_os = "linux")]
#[test]
fn the_program_opens_the_setup_and_hersir_chief_never_asks() {
    use std::io::{Read, Write};
    use std::process::{Command, Stdio};
    let version = Command::new("script").arg("--version").output();
    if !version.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("util-linux")) {
        eprintln!("no util-linux script here: the terminal test is skipped");
        return;
    }
    for (args, until, leave) in [("", "Your name", &b"\x03"[..]), ("chief", "1 Chief", &b"\x1d"[..])] {
        let fake = waiting_hersir();
        let keychain = crate::fake::keychain(&fake.dir, Some(KEY));
        let home = Folder::new("ga444-home");
        let cmd = format!("stty cols 80 rows 24; '{}' {args}; echo EXIT=$?", env!("CARGO_BIN_EXE_hersir-tui"));
        let mut child = Command::new("script").args(["-qefc", &cmd, "/dev/null"]).env("SHELL", "/bin/sh").env("TERM", "xterm-256color").env("HERSIR_DATA_DIR", &fake.dir)
            .env("HERSIR_FAKE_KEYCHAIN", &keychain).env("XDG_CONFIG_HOME", home.0.join("config")).env("XDG_STATE_HOME", home.0.join("state")).env_remove("HERSIR_TUI_TEST_PANIC")
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        let out = Arc::new(Mutex::new(Vec::<u8>::new()));
        let mut stdout = child.stdout.take().unwrap();
        let reader = {
            let out = out.clone();
            std::thread::spawn(move || {
                let mut buf = [0u8; 4096];
                while let Ok(n) = stdout.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    out.lock().unwrap().extend_from_slice(&buf[..n]);
                }
            })
        };
        let mut stdin = child.stdin.take().unwrap();
        let mut answered = 0;
        let mut wait = |what: &str, stdin: &mut std::process::ChildStdin| {
            let start = Instant::now();
            loop {
                let all = String::from_utf8_lossy(&out.lock().unwrap()).into_owned();
                // a terminal answers where its cursor is
                while answered < all.matches("\x1b[6n").count() {
                    stdin.write_all(b"\x1b[1;1R").unwrap();
                    stdin.flush().unwrap();
                    answered += 1;
                }
                if all.contains(what) {
                    return all;
                }
                assert!(start.elapsed() < Duration::from_secs(20), "waited 20 s for {what}: {all:?}");
                std::thread::sleep(Duration::from_millis(50));
            }
        };
        wait(until, &mut stdin);
        std::thread::sleep(Duration::from_millis(600));
        stdin.write_all(leave).unwrap();
        stdin.flush().unwrap();
        let all = wait("EXIT=", &mut stdin);
        drop(stdin);
        let _ = child.wait();
        reader.join().unwrap();
        assert!(all.contains("EXIT=0"), "{args}: {all:?}");
        let asked = fake.calls().iter().any(|(c, _)| c == "onboarding_pending");
        assert_eq!((asked, all.contains("Welcome to Hersir")), (args.is_empty(), args.is_empty()), "hersir-tui {args}");
        assert!(!fake.calls().iter().any(|(c, _)| c == "skip_onboarding" || c == "finish_onboarding" || c == "save_project"));
    }
}
