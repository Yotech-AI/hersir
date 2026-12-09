// Linux and macOS only: Hersir's MCP socket (a Unix socket); the prompt tests use GA-408's Python fake of Claude Code and Codex.
#![cfg(unix)]
//! GA-435 QA: the terminal Chief's MCP connection lists Hersir's cards, projects, clients, agents, people and docs as MCP
//! resources, which Claude Code's `@` lists next to files. Against Hersir's real socket, with the token the terminal Chief's
//! key has (`{"chat": <its chat>}`, any session):
//!
//! - `initialize` declares `resources` with `listChanged: true`; `resources/list` is one page (no `nextCursor`) with every
//!   card that isn't archived (done and cancelled too), each project, client, agent, person and doc, with the URI, name and
//!   description the card gives, as `application/json`.
//! - `resources/read` of each kind answers as its read tool does, called on the same connection: get_task without comments,
//!   runs and files; get_project; get_client; the row of list_agents and of list_people; read_doc, its text cut at 20,000
//!   characters with `… (cut: read_doc gives the rest)`. An unknown or archived item: `resource not found: <uri>`.
//! - While the connection is open: a card created, renamed, moved, archived or restored, and a project, client, agent,
//!   person or doc added, renamed or removed, each send `notifications/resources/list_changed` within 5 seconds, and the next
//!   list has the change; ten card changes within a second send one or two.
//! - Every other token gets what it got before: a chat in the window, a board check, a question, and the terminal's chat
//!   with a check: "method not found" for `resources/list`; Claude Desktop with MCP Apps: only its views.
//! - On Claude Code the terminal's system prompt has the card's line word for word, on Codex not; the `--settings` Hersir
//!   gives Claude Code have no permission rule; Claude Code's own resource tools on Hersir's server don't mark the session.
//!
//! Not covered here: Claude Code's own `@` menu and its attaching of a picked item (Jefsev checks it at review).
use std::time::Duration;

use gizai_core::model::{AgentInput, ClientInput, ProjectInput, TaskFilter, TaskInput, TaskPatch};
use gizai_core::{chat as core_chat, clients, comments, docs, projects, tasks, team, tokens, users};
use gizai_lib::{AppState, chief_terminal, mcp};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::net::UnixStream;
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};

/// The card's line, word for word.
const AT_LINE: &str = "A message may mention Hersir items with Claude Code's @, as @hersir:task://GA-12 or @hersir:project://GA: the item's details come attached; look up the rest with Hersir's tools.";
const CUT: &str = "… (cut: read_doc gives the rest)";
const WAIT: Duration = Duration::from_secs(20);

struct S {
    st: AppState,
    _dir: tempfile::TempDir,
    lead: String,
    qa: String,
    acme: String,
    bare_client: String,
    ga: String,
    jef: String,
    long_doc: String,
    short_doc: String,
    _server: tokio::task::JoinHandle<()>,
}

fn state_id(st: &AppState, category: &str) -> String {
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    team::get(&st.db, &team_id).unwrap().states.into_iter().find(|s| s.category == category).unwrap_or_else(|| panic!("no {category} column")).id
}

/// A Hersir with the Chief (Chat on, a title) and a QA agent without a title; clients Acme (a legal name) and Bare (none);
/// projects GA (client Acme) and KADE (no client); a person with a handle; docs in GA, one longer than 20,000 characters;
/// cards GA-1 (with a comment), GA-2 done, GA-3 cancelled, GA-4 archived, KADE-1.
fn setup() -> S {
    let dir = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let st = gizai_lib::test_state(dir.path());
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let lead = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Team Lead".into(), role_key: "lead".into(),
        title: Some("Chief of staff".into()), chat_enabled: Some(true), ..Default::default() }).unwrap();
    let qa = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Test Pilot".into(), role_key: "qa".into(), ..Default::default() }).unwrap();
    let acme = clients::create(&st.db, &st.you_id, ClientInput { name: "Acme".into(), legal_name: Some("Acme Holding B.V.".into()), ..Default::default() }).unwrap();
    let bare_client = clients::create(&st.db, &st.you_id, ClientInput { name: "Bare Client".into(), ..Default::default() }).unwrap();
    let ga = projects::create(&st.db, &st.you_id, ProjectInput { name: "Giz AI".into(), key: "GA".into(), client_id: Some(acme.clone()),
        ..Default::default() }).unwrap();
    let kade = projects::create(&st.db, &st.you_id, ProjectInput { name: "Kade".into(), key: "KADE".into(), ..Default::default() }).unwrap();
    let jef = users::create(&st.db, &st.you_id, "Jef Tester", Some("jef@example.invalid")).unwrap();
    let long_doc = docs::create(&st.db, &st.you_id, &ga, "Design notes").unwrap();
    // 25,000 characters, many of them more than one byte: the cut counts characters
    let body: String = "é".repeat(19_990) + &"ab·".repeat(1_670);
    assert_eq!(body.chars().count(), 19_990 + 5_010);
    let v = docs::get(&st.db, &long_doc).unwrap().current_version;
    docs::save(&st.db, &st.you_id, &long_doc, &body, v).unwrap();
    let short_doc = docs::create(&st.db, &st.you_id, &ga, "Short one").unwrap();
    let v = docs::get(&st.db, &short_doc).unwrap().current_version;
    docs::save(&st.db, &st.you_id, &short_doc, "Just this.", v).unwrap();
    let card = |project: &str, title: &str| tasks::create(&st.db, &st.you_id, TaskInput { project_id: project.into(), title: title.into(),
        ..Default::default() }).unwrap();
    let ga1 = card(&ga, "Fix the login");
    comments::add(&st.db, &st.you_id, &ga1, "A comment the resource leaves out.", None).unwrap();
    let ga2 = card(&ga, "Done one");
    tasks::move_to(&st.db, &st.you_id, &ga2, &state_id(&st, "done"), "").unwrap();
    let ga3 = card(&ga, "Cancelled one");
    // no Cancelled column by default: one after Done
    let cancelled = team::add_state(&st.db, &st.you_id, &team_id, "Cancelled", &state_id(&st, "done"), "cancelled").unwrap();
    tasks::move_to(&st.db, &st.you_id, &ga3, &cancelled, "").unwrap();
    let ga4 = card(&ga, "Archived one");
    tasks::move_to(&st.db, &st.you_id, &ga4, &state_id(&st, "done"), "").unwrap();
    tasks::archive(&st.db, &st.you_id, &ga4).unwrap();
    card(&kade, "Kade card");
    let server = mcp::start(&st).unwrap();
    S { st, _dir: dir, lead, qa, acme, bare_client, ga, jef, long_doc, short_doc, _server: server }
}

impl S {
    /// The token the terminal Chief's key has (its `run` left out: that holds a token to the turn's own processes).
    fn terminal_token(&self, name: Option<&str>) -> String {
        let thread = chief_terminal::thread_named(&self.st, name).unwrap().thread_id;
        tokens::mint(&self.st.db, &self.lead, json!({"chat": thread}), 600_000).unwrap()
    }
    fn token(&self, scope: Value) -> String {
        tokens::mint(&self.st.db, &self.lead, scope, 600_000).unwrap()
    }
    fn id_of(&self, identifier: &str) -> String {
        tasks::id_of(&self.st.db, identifier).unwrap()
    }
}

struct Conn {
    lines: Lines<BufReader<OwnedReadHalf>>,
    w: OwnedWriteHalf,
    id: i64,
}

impl Conn {
    /// The hello with the token, then `initialize` as Claude Code (`params`); its answer.
    async fn open(st: &AppState, token: &str, params: Value) -> (Conn, Value) {
        let (r, mut w) = UnixStream::connect(&st.mcp_socket).await.unwrap().into_split();
        w.write_all(gizai_mcp::hello_line(token).as_bytes()).await.unwrap();
        let mut c = Conn { lines: BufReader::new(r).lines(), w, id: 0 };
        let (init, _) = c.ask("initialize", params).await;
        c.w.write_all(format!("{}\n", json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).as_bytes()).await.unwrap();
        (c, init)
    }
    async fn claude_code(st: &AppState, token: &str) -> (Conn, Value) {
        Conn::open(st, token, json!({"protocolVersion": "2025-06-18", "capabilities": {"roots": {}},
            "clientInfo": {"name": "claude-code", "version": "2.1.337"}})).await
    }
    /// A request's answer, and the notifications before it.
    async fn ask(&mut self, method: &str, params: Value) -> (Value, Vec<Value>) {
        self.id += 1;
        let msg = json!({"jsonrpc": "2.0", "id": self.id, "method": method, "params": params});
        self.w.write_all(format!("{msg}\n").as_bytes()).await.unwrap();
        let mut notes = vec![];
        loop {
            let line = match tokio::time::timeout(WAIT, self.lines.next_line()).await {
                Ok(Ok(Some(l))) => l,
                Ok(_) => panic!("Hersir closed the connection"),
                Err(_) => panic!("Hersir didn't answer {method} in time"),
            };
            let v: Value = serde_json::from_str(&line).unwrap();
            if v["id"] == self.id {
                return (v, notes);
            }
            assert!(v.get("id").is_none(), "an answer to another request: {v}");
            notes.push(v);
        }
    }
    async fn list(&mut self) -> Vec<Value> {
        let (r, _) = self.ask("resources/list", json!({})).await;
        assert!(r["result"].get("nextCursor").is_none(), "one page: {}", r["result"].get("nextCursor").unwrap());
        r["result"]["resources"].as_array().unwrap_or_else(|| panic!("{r}")).clone()
    }
    /// resources/read: the item parsed from its text, after checking its content's uri and mimeType.
    async fn read(&mut self, uri: &str) -> Value {
        let (r, _) = self.ask("resources/read", json!({"uri": uri})).await;
        let contents = r["result"]["contents"].as_array().unwrap_or_else(|| panic!("{uri}: {r}"));
        assert_eq!(contents.len(), 1, "{r}");
        assert_eq!(contents[0]["uri"], uri, "{r}");
        assert_eq!(contents[0]["mimeType"], "application/json", "{r}");
        serde_json::from_str(contents[0]["text"].as_str().unwrap()).unwrap()
    }
    /// A tool's answer on the same connection, parsed.
    async fn tool(&mut self, name: &str, args: Value) -> Value {
        let (r, _) = self.ask("tools/call", json!({"name": name, "arguments": args})).await;
        assert_eq!(r["result"]["isError"], false, "{name}: {r}");
        serde_json::from_str(r["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
    }
    /// The notifications within `d`.
    async fn notes_within(&mut self, d: Duration) -> Vec<Value> {
        let end = tokio::time::Instant::now() + d;
        let mut out = vec![];
        while let Ok(line) = tokio::time::timeout_at(end, self.lines.next_line()).await {
            out.push(serde_json::from_str(&line.unwrap().expect("Hersir closed the connection")).unwrap());
        }
        out
    }
    /// Waits up to 5 seconds for `notifications/resources/list_changed`.
    async fn told(&mut self, what: &str) {
        let line = tokio::time::timeout(Duration::from_secs(5), self.lines.next_line()).await
            .unwrap_or_else(|_| panic!("{what}: no notifications/resources/list_changed within 5 seconds")).unwrap().unwrap();
        assert_eq!(serde_json::from_str::<Value>(&line).unwrap(), json!({"jsonrpc": "2.0", "method": "notifications/resources/list_changed"}),
                   "{what}");
    }
}

fn find<'a>(list: &'a [Value], uri: &str) -> Option<&'a Value> {
    list.iter().find(|r| r["uri"] == uri)
}

fn entry(uri: &str, name: &str, description: Option<&str>) -> Value {
    let mut v = json!({"uri": uri, "name": name, "mimeType": "application/json"});
    if let Some(d) = description {
        v["description"] = json!(d);
    }
    v
}

// ---- the list ----

#[tokio::test(flavor = "multi_thread")]
async fn the_terminal_chiefs_connection_declares_resources_and_lists_every_item_as_the_card_says() {
    let s = setup();
    let (mut c, init) = Conn::claude_code(&s.st, &s.terminal_token(None)).await;
    assert_eq!(init["result"]["capabilities"]["resources"], json!({"listChanged": true}), "{init}");
    assert!(init["result"]["capabilities"].get("extensions").is_none(), "{init}");
    let list = c.list().await;
    assert!(list.iter().all(|r| r["mimeType"] == "application/json"), "{list:?}");

    // every card that isn't archived, done and cancelled ones too: as tasks::list has them
    let cards = tasks::list(&s.st.db, &TaskFilter::default()).unwrap();
    for t in &cards {
        let want = entry(&format!("task://{}", t.identifier), &format!("{} - {}", t.identifier, t.title),
                         Some(&format!("{} · {}", t.project_name.as_deref().unwrap(), t.state_name)));
        assert_eq!(find(&list, &format!("task://{}", t.identifier)), Some(&want), "{}", t.identifier);
    }
    let done = cards.iter().find(|t| t.title == "Done one").unwrap();
    let column = |cat: &str| { let id = state_id(&s.st, cat); cards.iter().find(|t| t.state_id == id).unwrap().state_name.clone() };
    assert_eq!(find(&list, &format!("task://{}", done.identifier)).unwrap()["description"], format!("Giz AI · {}", column("done")));
    let cancelled = cards.iter().find(|t| t.title == "Cancelled one").unwrap();
    assert_eq!(find(&list, &format!("task://{}", cancelled.identifier)).unwrap()["description"], format!("Giz AI · {}", column("cancelled")));
    let archived = tasks::archived(&s.st.db, None).unwrap();
    assert_eq!(archived.len(), 1);
    assert!(find(&list, &format!("task://{}", archived[0].identifier)).is_none(), "an archived card isn't listed");
    assert_eq!(list.iter().filter(|r| r["uri"].as_str().unwrap().starts_with("task://")).count(), cards.len());

    // projects: key - name, the client's name (none without)
    assert_eq!(find(&list, "project://GA"), Some(&entry("project://GA", "GA - Giz AI", Some("Acme"))));
    assert_eq!(find(&list, "project://KADE"), Some(&entry("project://KADE", "KADE - Kade", None)));
    // clients: the name, the legal name if any
    assert_eq!(find(&list, &format!("client://{}", s.acme)), Some(&entry(&format!("client://{}", s.acme), "Acme", Some("Acme Holding B.V."))));
    assert_eq!(find(&list, &format!("client://{}", s.bare_client)), Some(&entry(&format!("client://{}", s.bare_client), "Bare Client", None)));
    // agents: the name, the title else the role; every agent once
    assert_eq!(find(&list, &format!("agent://{}", s.lead)), Some(&entry(&format!("agent://{}", s.lead), "Team Lead", Some("Chief of staff"))));
    assert_eq!(find(&list, &format!("agent://{}", s.qa)), Some(&entry(&format!("agent://{}", s.qa), "Test Pilot", Some("qa"))));
    let mut agents: Vec<String> = team::all_agents(&s.st.db).unwrap().into_iter().map(|(_, m)| m.actor_id).collect();
    agents.dedup();
    assert_eq!(list.iter().filter(|r| r["uri"].as_str().unwrap().starts_with("agent://")).count(), agents.len());
    // people: the name, @handle
    let people = users::list(&s.st.db).unwrap();
    for p in &people {
        let want = entry(&format!("person://{}", p.id), &p.name, Some(format!("@{}", p.handle)).filter(|_| !p.handle.trim().is_empty()).as_deref());
        assert_eq!(find(&list, &format!("person://{}", p.id)), Some(&want), "{}", p.name);
    }
    assert!(people.iter().any(|p| p.id == s.jef && !p.handle.is_empty()));
    assert_eq!(list.iter().filter(|r| r["uri"].as_str().unwrap().starts_with("person://")).count(), people.len());
    // docs: the title, key - project name
    assert_eq!(find(&list, &format!("doc://{}", s.long_doc)), Some(&entry(&format!("doc://{}", s.long_doc), "Design notes", Some("GA - Giz AI"))));
    assert_eq!(find(&list, &format!("doc://{}", s.short_doc)), Some(&entry(&format!("doc://{}", s.short_doc), "Short one", Some("GA - Giz AI"))));
    // and nothing else: no MCP Apps views for Claude Code
    let kinds = ["task://", "project://", "client://", "agent://", "person://", "doc://"];
    assert!(list.iter().all(|r| kinds.iter().any(|k| r["uri"].as_str().unwrap().starts_with(k))), "{list:?}");
    // the URIs are unique
    let mut uris: Vec<&str> = list.iter().map(|r| r["uri"].as_str().unwrap()).collect();
    uris.sort_unstable();
    let n = uris.len();
    uris.dedup();
    assert_eq!(uris.len(), n, "no item twice");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_named_sessions_connection_lists_them_too() {
    let s = setup();
    let (mut c, init) = Conn::claude_code(&s.st, &s.terminal_token(Some("dso"))).await;
    assert_eq!(init["result"]["capabilities"]["resources"]["listChanged"], true, "{init}");
    assert!(find(&c.list().await, "project://GA").is_some());
}

// ---- reading an item ----

#[tokio::test(flavor = "multi_thread")]
async fn reading_each_kind_answers_as_its_read_tool_does() {
    let s = setup();
    let (mut c, _) = Conn::claude_code(&s.st, &s.terminal_token(None)).await;

    // a card: get_task without its comments, runs and files
    let ga1 = tasks::get(&s.st.db, &s.id_of("GA-1")).unwrap();
    assert_eq!(ga1.title, "Fix the login");
    let read = c.read("task://GA-1").await;
    let tool = c.tool("get_task", json!({"task": "GA-1"})).await;
    assert_eq!(tool["comments"].as_array().unwrap().len(), 1, "get_task has the comment: {tool}");
    assert_eq!(read.as_object().unwrap().keys().collect::<Vec<_>>(), ["task"], "no comments, runs or files: {read}");
    assert_eq!(read["task"], tool["task"]);
    assert_eq!(read["task"]["task"], "GA-1");
    // a done card reads too
    let done = tasks::list(&s.st.db, &TaskFilter::default()).unwrap().into_iter().find(|t| t.title == "Done one").unwrap();
    assert_eq!(c.read(&format!("task://{}", done.identifier)).await["task"]["title"], "Done one");

    // a project: get_project's answer
    assert_eq!(c.read("project://GA").await, c.tool("get_project", json!({"project": "GA"})).await);
    // a client: get_client's answer
    assert_eq!(c.read(&format!("client://{}", s.acme)).await, c.tool("get_client", json!({"client": s.acme})).await);
    // an agent and a person: their row of list_agents and of list_people
    let agents = c.tool("list_agents", json!({})).await;
    let row = agents["agents"].as_array().unwrap().iter().find(|a| a["id"] == s.qa.as_str()).unwrap().clone();
    assert_eq!(c.read(&format!("agent://{}", s.qa)).await, row);
    let people = c.tool("list_people", json!({})).await;
    let row = people["people"].as_array().unwrap().iter().find(|p| p["id"] == s.jef.as_str()).unwrap().clone();
    assert_eq!(c.read(&format!("person://{}", s.jef)).await, row);

    // a doc: read_doc's answer; a short text as it is
    assert_eq!(c.read(&format!("doc://{}", s.short_doc)).await, c.tool("read_doc", json!({"doc": s.short_doc})).await);
    // more than 20,000 characters: cut, ending with the card's words
    let read = c.read(&format!("doc://{}", s.long_doc)).await;
    let mut tool = c.tool("read_doc", json!({"doc": s.long_doc})).await;
    let full = tool["doc"]["body_md"].as_str().unwrap().to_string();
    assert_eq!(full.chars().count(), 25_000, "read_doc gives all of it");
    let body = read["doc"]["body_md"].as_str().unwrap();
    assert!(body.ends_with("… (cut: read_doc gives the rest)"), "{}", &body[body.len() - 80..]);
    let kept = body.strip_suffix(CUT).unwrap();
    assert_eq!(kept.chars().count(), 20_000);
    assert_eq!(kept, full.chars().take(20_000).collect::<String>());
    tool["doc"]["body_md"] = json!(body);
    assert_eq!(read, tool, "the rest of read_doc's answer as it is");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unknown_or_archived_item_is_resource_not_found() {
    let s = setup();
    let (mut c, _) = Conn::claude_code(&s.st, &s.terminal_token(None)).await;
    let archived = tasks::archived(&s.st.db, None).unwrap()[0].identifier.clone();
    for uri in ["task://NOPE-1".to_string(), format!("task://{archived}"), "project://NOPE".into(), "client://nope".into(),
                "agent://nope".into(), format!("agent://{}", s.jef), "person://nope".into(), format!("person://{}", s.qa), "doc://nope".into(),
                "task://".into(), "file://x".into(), "ui://hersir/app.html".into()] {
        let (r, _) = c.ask("resources/read", json!({"uri": uri})).await;
        assert_eq!(r["error"]["code"], -32002, "{uri}: {r}");
        assert_eq!(r["error"]["message"], format!("resource not found: {uri}"), "{r}");
    }
    let (r, _) = c.ask("resources/read", json!({"uri": "task://NOPE-1"})).await;
    assert_eq!(r["error"]["message"], "resource not found: task://NOPE-1");
}

// ---- telling Claude Code ----

#[tokio::test(flavor = "multi_thread")]
async fn a_card_created_renamed_moved_archived_or_restored_is_told_within_5_seconds_and_listed_next() {
    let s = setup();
    let token = s.terminal_token(None);
    let db = &s.st.db;
    let you = &s.st.you_id;
    // each on a connection of its own: a first change after a quiet while is told at once
    let (mut c, _) = Conn::claude_code(&s.st, &token).await;
    let id = tasks::create(db, you, TaskInput { project_id: s.ga.clone(), title: "Brand new card".into(), ..Default::default() }).unwrap();
    let ident = tasks::get(db, &id).unwrap().identifier;
    let uri = format!("task://{ident}");
    c.told("created").await;
    assert_eq!(find(&c.list().await, &uri).unwrap()["name"], format!("{ident} - Brand new card"));

    let (mut c, _) = Conn::claude_code(&s.st, &token).await;
    tasks::update(db, you, &id, TaskPatch { title: Some("Renamed card".into()), ..Default::default() }).unwrap();
    c.told("renamed").await;
    assert_eq!(find(&c.list().await, &uri).unwrap()["name"], format!("{ident} - Renamed card"));

    let (mut c, _) = Conn::claude_code(&s.st, &token).await;
    // to Done, so it can be archived next
    tasks::move_to(db, you, &id, &state_id(&s.st, "done"), "").unwrap();
    c.told("moved").await;
    let column = tasks::get(db, &id).unwrap().state_name;
    assert_eq!(find(&c.list().await, &uri).unwrap()["description"], format!("Giz AI · {column}"));

    let (mut c, _) = Conn::claude_code(&s.st, &token).await;
    tasks::archive(db, you, &id).unwrap();
    c.told("archived").await;
    assert!(find(&c.list().await, &uri).is_none());
    let (r, _) = c.ask("resources/read", json!({"uri": uri})).await;
    assert_eq!(r["error"]["code"], -32002, "{r}");

    let (mut c, _) = Conn::claude_code(&s.st, &token).await;
    tasks::restore(db, you, &id).unwrap();
    c.told("restored").await;
    assert!(find(&c.list().await, &uri).is_some());

    // a change the list doesn't show (a comment) tells nothing
    let (mut c, _) = Conn::claude_code(&s.st, &token).await;
    comments::add(db, you, &id, "Just a comment.", None).unwrap();
    tasks::update(db, you, &id, TaskPatch { description_md: Some("Only the description.".into()), ..Default::default() }).unwrap();
    assert!(c.notes_within(Duration::from_secs(3)).await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_project_client_agent_person_or_doc_added_renamed_or_removed_is_told() {
    let s = setup();
    let token = s.terminal_token(None);
    let db = &s.st.db;
    let you = &s.st.you_id;
    let team_id = team::list(db).unwrap()[0].id.clone();
    let steps: Vec<(&str, Box<dyn Fn() + Send + Sync + '_>, Box<dyn Fn(&[Value]) -> bool + Send + Sync + '_>)> = vec![
        ("project added", Box::new(|| { projects::create(db, you, ProjectInput { name: "New Project".into(), key: "NEWP".into(), ..Default::default() }).unwrap(); }),
         Box::new(|l| find(l, "project://NEWP").is_some_and(|r| r["name"] == "NEWP - New Project"))),
        ("project renamed", Box::new(|| { projects::update(db, you, &s.ga, ProjectInput { name: "Giz AI Two".into(), key: "GA".into(),
            client_id: Some(s.acme.clone()), ..Default::default() }).unwrap(); }),
         Box::new(|l| find(l, "project://GA").is_some_and(|r| r["name"] == "GA - Giz AI Two"))),
        ("client renamed", Box::new(|| { clients::update(db, you, &s.bare_client, ClientInput { name: "Bare Renamed".into(), ..Default::default() }).unwrap(); }),
         Box::new(|l| find(l, &format!("client://{}", s.bare_client)).is_some_and(|r| r["name"] == "Bare Renamed"))),
        ("client removed", Box::new(|| { clients::archive(db, you, &s.bare_client).unwrap(); }),
         Box::new(|l| find(l, &format!("client://{}", s.bare_client)).is_none())),
        ("agent added", Box::new(|| { team::add_agent(db, you, &team_id, AgentInput { name: "Fresh Agent".into(), role_key: "backend".into(),
            ..Default::default() }).unwrap(); }),
         Box::new(|l| l.iter().any(|r| r["name"] == "Fresh Agent" && r["uri"].as_str().unwrap().starts_with("agent://")))),
        ("person added", Box::new(|| { users::create(db, you, "Another Person", None).unwrap(); }),
         Box::new(|l| l.iter().any(|r| r["name"] == "Another Person" && r["uri"].as_str().unwrap().starts_with("person://")))),
        ("doc added", Box::new(|| { docs::create(db, you, &s.ga, "Fresh doc").unwrap(); }),
         Box::new(|l| l.iter().any(|r| r["name"] == "Fresh doc" && r["uri"].as_str().unwrap().starts_with("doc://")))),
        ("doc renamed", Box::new(|| { docs::rename(db, you, &s.short_doc, "Short one renamed").unwrap(); }),
         Box::new(|l| find(l, &format!("doc://{}", s.short_doc)).is_some_and(|r| r["name"] == "Short one renamed"))),
    ];
    for (what, change, shows) in steps {
        let (mut c, _) = Conn::claude_code(&s.st, &token).await;
        change();
        c.told(what).await;
        assert!(shows(&c.list().await), "{what}: the next list has it");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ten_card_changes_within_a_second_send_one_or_two_notifications() {
    let s = setup();
    let (mut c, _) = Conn::claude_code(&s.st, &s.terminal_token(None)).await;
    for n in 0..10 {
        tasks::create(&s.st.db, &s.st.you_id, TaskInput { project_id: s.ga.clone(), title: format!("Busy {n}"), ..Default::default() }).unwrap();
        tokio::time::sleep(Duration::from_millis(90)).await;
    }
    let notes = c.notes_within(Duration::from_secs(8)).await;
    assert!((1..=2).contains(&notes.len()), "one or two, not ten: {notes:?}");
    let list = c.list().await;
    assert_eq!(list.iter().filter(|r| r["name"].as_str().unwrap().contains(" - Busy ")).count(), 10);
}

/// The shim binary, target/debug/hersir-mcp, built from this tree once per test program, as GA-408's tests build it.
fn shim() -> std::path::PathBuf {
    static BUILT: std::sync::Once = std::sync::Once::new();
    let path = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../target/debug/hersir-mcp"));
    BUILT.call_once(|| {
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let ok = std::process::Command::new(cargo).args(["build", "-q", "-p", "gizai-mcp", "--bin", "hersir-mcp"])
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/..")).status().map(|s| s.success()).unwrap_or(false);
        assert!(ok && path.is_file(), "could not build hersir-mcp (the crate gizai-mcp)");
    });
    path
}

/// Claude Code talks to Hersir through the shim on stdio: the notification reaches its stdin between answers, and the
/// list and a read work as on the socket.
#[tokio::test(flavor = "multi_thread")]
async fn through_the_hersir_mcp_shim_claude_code_gets_the_notification_and_the_items() {
    let s = setup();
    let shim = tokio::task::spawn_blocking(shim).await.unwrap();
    let mut child = tokio::process::Command::new(shim).env("HERSIR_SOCKET", &s.st.mcp_socket).env("HERSIR_TOKEN", s.terminal_token(None))
        .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).kill_on_drop(true).spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut next = async || -> Value {
        let line = tokio::time::timeout(WAIT, out.next_line()).await.expect("a line from the shim").unwrap().expect("the shim ended");
        serde_json::from_str(&line).unwrap()
    };
    let mut send = async |v: Value| stdin.write_all(format!("{v}\n").as_bytes()).await.unwrap();
    send(json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {},
        "clientInfo": {"name": "claude-code", "version": "2.1.337"}}})).await;
    let init = next().await;
    assert_eq!(init["result"]["capabilities"]["resources"], json!({"listChanged": true}), "{init}");
    send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).await;
    let id = tasks::create(&s.st.db, &s.st.you_id, TaskInput { project_id: s.ga.clone(), title: "Through the shim".into(), ..Default::default() }).unwrap();
    let ident = tasks::get(&s.st.db, &id).unwrap().identifier;
    let at = std::time::Instant::now();
    let note = next().await;
    assert_eq!(note, json!({"jsonrpc": "2.0", "method": "notifications/resources/list_changed"}));
    assert!(at.elapsed() <= Duration::from_secs(5), "{:?}", at.elapsed());
    send(json!({"jsonrpc": "2.0", "id": 2, "method": "resources/list", "params": {}})).await;
    let list = next().await;
    assert_eq!(list["id"], 2, "{list}");
    assert!(find(list["result"]["resources"].as_array().unwrap(), &format!("task://{ident}")).is_some(), "{list}");
    send(json!({"jsonrpc": "2.0", "id": 3, "method": "resources/read", "params": {"uri": format!("task://{ident}")}})).await;
    let read = next().await;
    let item: Value = serde_json::from_str(read["result"]["contents"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(item["task"]["title"], "Through the shim", "{read}");
    drop(send);
    drop(stdin);
    let status = tokio::time::timeout(WAIT, child.wait()).await.expect("the shim exits when Claude Code closes stdin").unwrap();
    assert!(status.success(), "{status}");
}

// ---- every other connection ----

#[tokio::test(flavor = "multi_thread")]
async fn other_tokens_get_method_not_found_and_claude_desktop_only_its_views() {
    let s = setup();
    let window_chat = core_chat::create_thread(&s.st.db, &s.st.you_id, &s.lead, "In the window").unwrap();
    let terminal = chief_terminal::thread(&s.st).unwrap().thread_id;
    for (what, scope) in [("a chat in the window", json!({"chat": window_chat})), ("a board check", json!({"check": "R1"})),
                          ("a question", json!({"question": "R2"})), ("no chat", json!({})),
                          ("the terminal's chat on a board check", json!({"chat": terminal, "check": "R3"})),
                          ("the terminal's chat on a question", json!({"chat": terminal, "question": "R4"}))] {
        let (mut c, init) = Conn::claude_code(&s.st, &s.token(scope)).await;
        assert!(init["result"]["capabilities"].get("resources").is_none(), "{what}: {init}");
        for method in ["resources/list", "resources/templates/list", "resources/read"] {
            let (r, _) = c.ask(method, json!({"uri": "task://GA-1"})).await;
            assert_eq!(r["error"]["code"], -32601, "{what} {method}: {r}");
            assert_eq!(r["error"]["message"], format!("method not found: {method}"), "{what}");
        }
        tasks::create(&s.st.db, &s.st.you_id, TaskInput { project_id: s.ga.clone(), title: format!("Not told to {what}"), ..Default::default() }).unwrap();
        assert!(c.notes_within(Duration::from_millis(2500)).await.is_empty(), "{what}");
    }
    // Claude Desktop with MCP Apps: only its views, as before
    let desktop = tokens::mint_lasting(&s.st.db, &s.st.you_id, gizai_lib::claude_desktop::scope()).unwrap();
    let (mut c, init) = Conn::open(&s.st, &desktop, json!({"protocolVersion": "2025-11-25",
        "capabilities": {"extensions": {"io.modelcontextprotocol/ui": {"mimeTypes": ["text/html;profile=mcp-app"]}}},
        "clientInfo": {"name": "claude-ai", "version": "0.14.0"}})).await;
    assert_eq!(init["result"]["capabilities"]["resources"], json!({"listChanged": false}), "{init}");
    let list = c.list().await;
    assert!(!list.is_empty());
    assert!(list.iter().all(|r| r["mimeType"] == "text/html;profile=mcp-app" && r["uri"].as_str().unwrap().starts_with("ui://")), "{list:?}");
    let (r, _) = c.ask("resources/read", json!({"uri": "task://GA-1"})).await;
    assert_eq!(r["error"]["code"], -32002, "{r}");
}

// ---- the Chief's prompt and Claude Code's settings (GA-408's fake CLI) ----

mod terminal {
    use gizai_lib::chief_terminal::{self, Opened};
    use serde_json::{Value, json};

    use super::super::ga408_chief_terminal_hook_test::{CODEX, T, after, setup};
    use super::AT_LINE;

    async fn open(t: &T, runs_on: Option<&str>) -> Opened {
        let (st, r) = (t.st.clone(), runs_on.map(String::from));
        tokio::task::spawn_blocking(move || chief_terminal::open(&st, 120, 40, r.as_deref(), false)).await.unwrap().unwrap()
    }

    #[test]
    fn the_line_is_the_cards_word_for_word() {
        assert_eq!(chief_terminal::AT_ITEMS, AT_LINE);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn on_claude_code_the_prompt_has_the_line_and_its_settings_have_no_permission_rule() {
        let t = setup().await;
        let o = open(&t, None).await;
        let start = t.started(1).await;
        let prompt = after(&start["argv"], "--append-system-prompt").expect("--append-system-prompt");
        assert_eq!(prompt.matches(AT_LINE).count(), 1, "{prompt}");
        assert!(prompt.contains(&format!("- {AT_LINE}\n")), "a line of the terminal's list: {prompt}");
        let settings: Value = serde_json::from_str(&after(&start["argv"], "--settings").expect("--settings")).unwrap();
        // if Hersir gave Claude Code a rule to read resources, it would allow only Hersir's server: it gives none
        assert!(settings.get("permissions").is_none(), "{settings}");
        assert!(!settings.to_string().contains("allow"), "{settings}");
        // Claude Code's own resource tools on Hersir's server are Hersir's reads: no mark, no ask, and acting calls run at once
        for (tool, input) in [("ListMcpResourcesTool", json!({"server": "hersir"})),
                              ("ReadMcpResourceTool", json!({"server": "hersir", "uri": "task://KADE-1"}))] {
            let u = t.using(&o.id, true, tool, input).await;
            assert_eq!(u.decision, None, "{tool}");
        }
        assert!(t.outside_notes(&o.thread_id).is_empty(), "{:?}", t.outside_notes(&o.thread_id));
        let u = t.using(&o.id, true, "mcp__hersir__create_task", super::super::ga408_chief_terminal_hook_test::create("After reading resources")).await;
        assert_eq!(u.decision, None, "the session isn't marked");
        assert_eq!(t.titled("After reading resources"), 1);
        // another server's resources are from outside Hersir: they mark the session, as before
        let u = t.using(&o.id, true, "ReadMcpResourceTool", json!({"server": "jira", "uri": "jira://X-1"})).await;
        assert_eq!(u.decision, None);
        assert_eq!(t.outside_notes(&o.thread_id).len(), 1, "{:?}", t.outside_notes(&o.thread_id));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn on_codex_the_prompt_has_no_such_line() {
        let t = setup().await;
        open(&t, Some(CODEX)).await;
        let start = t.started(1).await;
        let args: Vec<String> = serde_json::from_value(start["argv"].clone()).unwrap();
        let instructions = args.iter().find(|a| a.starts_with("developer_instructions=")).expect("developer_instructions");
        let prompt: String = serde_json::from_str(&instructions["developer_instructions=".len()..]).unwrap();
        assert!(prompt.contains("## In the terminal"), "{prompt}");
        assert!(!prompt.contains("@hersir:") && !prompt.contains("Claude Code's @"), "{prompt}");
    }
}
