// The Team Lead's Gizai tools, called the way the MCP server calls them.
use gizai_core::model::*;
use gizai_core::{projects, tasks, team};
use gizai_lib::{AppState, tools};
use serde_json::{Value, json};

struct T {
    st: AppState,
    lead: String,
    _dir: tempfile::TempDir,
}

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude.sh");

fn setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(dir.path());
    // the fake answers Claude Code's model list (opus, sonnet, haiku, fable, default)
    gizai_core::settings::set(&st.db, "claude_bin", &FAKE.to_string()).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let lead = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    T { st, lead, _dir: dir }
}

impl T {
    async fn call(&self, name: &str, args: Value) -> Result<Value, String> {
        tools::call(&self.st, &self.lead, name, args).await
    }
    async fn ok(&self, name: &str, args: Value) -> Value {
        self.call(name, args).await.unwrap_or_else(|e| panic!("{name} failed: {e}"))
    }
    /// GA-352: a call chat makes only with the user's Approve (a CLI that doesn't keep the agent to its allowed commands, a
    /// looser permission mode): outside a chat it is refused, in a chat it waits, and Approve runs it as kept.
    async fn approved(&self, name: &str, args: Value) {
        let e = self.call(name, args.clone()).await.expect_err("outside a chat it is refused");
        assert!(e.starts_with(&format!("{name} wasn't run: ")) && e.contains("nothing changed"), "{e}");
        let thread = gizai_core::chat::create_thread(&self.st.db, &self.st.you_id, &self.lead, "Approve it").unwrap();
        let e = tools::call_in(&self.st, &self.lead, Some(&thread), name, args).await.expect_err("in a chat it waits for Approve");
        assert!(e.starts_with(&format!("{name} wasn't run: ")) && e.contains("Hersir keeps the call"), "{e}");
        let kept = gizai_lib::pending::list(&self.st, &thread).unwrap();
        assert_eq!(kept.len(), 1);
        let done = gizai_lib::pending::approve(&self.st, &kept[0].action.id).await.unwrap();
        assert_eq!(done.status, "approved", "{:?}", done.result_md);
    }
    fn project(&self, name: &str, key: &str) -> String {
        projects::create(&self.st.db, &self.st.you_id, ProjectInput { name: name.into(), key: key.into(), ..Default::default() }).unwrap()
    }
}

#[test]
fn the_catalog_has_unique_names_and_object_schemas() {
    let cat = tools::catalog();
    assert!(cat.len() >= 33, "{}", cat.len());
    let mut names: Vec<&str> = cat.iter().map(|t| t.name.as_str()).collect();
    names.sort();
    let n = names.len();
    names.dedup();
    assert_eq!(names.len(), n, "duplicate tool names");
    for t in &cat {
        assert_eq!(t.input_schema["type"], "object", "{}", t.name);
        assert!(t.input_schema["properties"].is_object(), "{}", t.name);
        // GA-332 ends get_task's and get_project's descriptions with a sentence on agent time, word for word as its card
        // asks, which takes them past 600 characters: what comes before it stays under 600
        let before_ga332 = ["agent_time: what the agents' runs", "time_tracking: its agents' minutes"].iter()
            .fold(t.description.as_str(), |d, s| d.split(s).next().unwrap_or(d));
        assert!(!t.description.is_empty() && before_ga332.len() < 600, "{}: {} characters before GA-332's sentence", t.name, before_ga332.len());
        let reads = t.name.starts_with("get_") || t.name.starts_with("list_") || t.name.starts_with("read_") || t.name == "check_board"
            || matches!(t.name.as_str(), "memory_list" | "memory_search" | "memory_read")
            // HT-30: the Chief's read tool for how far a project is
            || t.name == "show_progress";
        assert_eq!(t.read_only, reads, "{}", t.name);
    }
    // HT-13: read_waiting is offered; read_inbox, its old name, still answers but isn't offered
    assert!(!cat.iter().any(|t| t.name == "read_inbox"), "read_inbox is no longer offered");
    for must in ["create_task", "read_waiting", "create_agent", "write_doc", "attach_file", "start_agent_run",
                 "memory_list", "memory_search", "memory_read", "memory_write", "memory_append", "memory_move"] {
        assert!(cat.iter().any(|t| t.name == must), "missing {must}");
    }
}

#[tokio::test]
async fn unknown_tools_and_missing_arguments_say_so() {
    let t = setup();
    assert!(t.call("drop_database", json!({})).await.unwrap_err().contains("unknown tool"));
    assert!(t.call("create_client", json!({})).await.unwrap_err().contains("name"));
}

#[tokio::test]
async fn create_client_then_find_it_by_name() {
    let t = setup();
    let r = t.ok("create_client", json!({"name": "Kade Logistics", "city": "Rotterdam", "email": "info@kade.nl"})).await;
    assert_eq!(r["ok"], true);
    assert_eq!(r["link"]["page"], "client");
    let got = t.ok("get_client", json!({"client": "kade logistics"})).await;
    assert_eq!(got["client"]["city"], "Rotterdam");
    let list = t.ok("list_clients", json!({})).await;
    assert_eq!(list["clients"][0]["name"], "Kade Logistics");
}

#[tokio::test]
async fn update_client_changes_only_the_given_fields() {
    let t = setup();
    t.ok("create_client", json!({"name": "Kade Logistics", "city": "Rotterdam", "email": "info@kade.nl", "notes_md": "Pays late."})).await;
    t.ok("update_client", json!({"client": "Kade", "city": "Delft"})).await;
    let got = t.ok("get_client", json!({"client": "Kade Logistics"})).await;
    assert_eq!(got["client"]["city"], "Delft");
    assert_eq!(got["client"]["email"], "info@kade.nl");
    assert_eq!(got["client"]["notes_md"], "Pays late.");
}

#[tokio::test]
async fn contacts_are_added_and_updated_by_name() {
    let t = setup();
    t.ok("create_client", json!({"name": "Kade Logistics"})).await;
    t.ok("save_contact", json!({"client": "Kade Logistics", "name": "Anna de Vries", "email": "anna@kade.nl", "is_primary": true})).await;
    t.ok("save_contact", json!({"client": "Kade Logistics", "contact": "Anna de Vries", "name": "Anna de Vries", "role": "CTO"})).await;
    let got = t.ok("get_client", json!({"client": "Kade Logistics"})).await;
    let contacts = got["contacts"].as_array().unwrap();
    assert_eq!(contacts.len(), 1);
    assert_eq!(contacts[0]["role"], "CTO");
    assert_eq!(contacts[0]["email"], "anna@kade.nl");
}

#[tokio::test]
async fn create_project_suggests_a_key_and_links_the_client_by_name() {
    let t = setup();
    t.ok("create_client", json!({"name": "Kade Logistics"})).await;
    let r = t.ok("create_project", json!({"name": "Kade portal", "client": "Kade Logistics", "goal_md": "Self-service for drivers."})).await;
    assert_eq!(r["project"]["key"], "KP");
    let p = t.ok("get_project", json!({"project": "KP"})).await;
    assert_eq!(p["project"]["client"], "Kade Logistics");
    assert_eq!(p["project"]["goal_md"], "Self-service for drivers.");
    // a second project with the same initials gets another key
    let r2 = t.ok("create_project", json!({"name": "Kade planner"})).await;
    assert_ne!(r2["project"]["key"], "KP");
}

#[tokio::test]
async fn create_project_suggests_a_key_of_at_most_six_characters_after_nine_collisions() {
    let t = setup();
    // GA-25: the tenth got ABCDE10, a key the project form can't hold. An archived project's key counts too.
    t.ok("create_project", json!({"name": "a b c d e f g h", "status": "archived"})).await;
    let mut keys = vec![];
    for _ in 0..11 {
        keys.push(t.ok("create_project", json!({"name": "a b c d e f g h"})).await["project"]["key"].as_str().unwrap().to_string());
    }
    assert_eq!(keys, ["ABCDE2", "ABCDE3", "ABCDE4", "ABCDE5", "ABCDE6", "ABCDE7", "ABCDE8", "ABCDE9", "ABCD10", "ABCD11", "ABCD12"]);
}

#[tokio::test]
async fn update_project_keeps_repo_and_colour() {
    let t = setup();
    let id = t.project("Kade portal", "KADE");
    let p = projects::get(&t.st.db, &id).unwrap();
    projects::update(&t.st.db, &t.st.you_id, &id, ProjectInput { name: p.name, key: p.key, repo_path: Some("/srv/kade".into()),
        color: Some("#7b9bff".into()), goal_md: Some("Goal".into()), ..Default::default() }).unwrap();
    t.ok("update_project", json!({"project": "KADE", "status": "paused"})).await;
    let p = projects::get(&t.st.db, &id).unwrap();
    assert_eq!(p.status, "paused");
    assert_eq!(p.repo_path.as_deref(), Some("/srv/kade"));
    assert_eq!(p.color.as_deref(), Some("#7b9bff"));
    assert_eq!(p.goal_md.as_deref(), Some("Goal"));
}

#[tokio::test]
async fn create_task_by_project_key_with_column_labels_and_assignee_names() {
    let t = setup();
    t.project("Kade portal", "KADE");
    let r = t.ok("create_task", json!({"project": "kade", "title": "Export invoices as CSV", "description_md": "As CSV.",
        "acceptance_md": "- [ ] a CSV downloads", "column": "to do", "labels": ["backend", "bug"], "assignee": "me", "priority": 2})).await;
    assert_eq!(r["task"]["identifier"], "KADE-1");
    assert_eq!(r["link"]["page"], "task");
    assert!(r["link"]["label"].as_str().unwrap().starts_with("KADE-1"));
    let task = tasks::get(&t.st.db, r["link"]["id"].as_str().unwrap()).unwrap();
    assert_eq!(task.state_name, "To do");
    assert_eq!(task.assignee_id.as_deref(), Some(t.st.you_id.as_str()));
    assert_eq!(task.priority, 2);
    let mut labels: Vec<String> = task.labels.iter().map(|l| l.name.clone()).collect();
    labels.sort();
    assert_eq!(labels, ["backend", "bug"]);
    // assign to an agent by name
    let r = t.ok("create_task", json!({"project": "Kade portal", "title": "Second", "assignee": "team lead"})).await;
    let task = tasks::get(&t.st.db, r["link"]["id"].as_str().unwrap()).unwrap();
    assert_eq!(task.assignee_id.as_deref(), Some(t.lead.as_str()));
}

#[tokio::test]
async fn get_task_by_identifier_includes_comments() {
    let t = setup();
    t.project("Kade portal", "KADE");
    t.ok("create_task", json!({"project": "KADE", "title": "Export", "description_md": "Long text"})).await;
    t.ok("comment_on_task", json!({"task": "kade-1", "body_md": "Started on this."})).await;
    let got = t.ok("get_task", json!({"task": "KADE-1"})).await;
    assert_eq!(got["task"]["description_md"], "Long text");
    assert_eq!(got["comments"][0]["body_md"], "Started on this.");
    assert_eq!(got["comments"][0]["author"], "Team Lead");
}

#[tokio::test]
async fn move_task_by_column_name() {
    let t = setup();
    t.project("Kade portal", "KADE");
    t.ok("create_task", json!({"project": "KADE", "title": "Export"})).await;
    let r = t.ok("move_task", json!({"task": "KADE-1", "column": "In progress"})).await;
    assert_eq!(r["task"]["column"], "In progress");
    let err = t.call("move_task", json!({"task": "KADE-1", "column": "Somewhere"})).await.unwrap_err();
    assert!(err.contains("Backlog") && err.contains("Done"), "{err}");
}

#[tokio::test]
async fn update_task_sets_labels_and_clears_a_hold() {
    let t = setup();
    t.project("Kade portal", "KADE");
    t.ok("create_task", json!({"project": "KADE", "title": "Export", "labels": ["bug"]})).await;
    t.ok("update_task", json!({"task": "KADE-1", "hold": "needs_decision", "hold_reason": "Which format?"})).await;
    let waiting = t.ok("read_waiting", json!({})).await;
    assert_eq!(waiting["count"], 1);
    assert_eq!(waiting["items"][0]["reason"], "Which format?");
    t.ok("update_task", json!({"task": "KADE-1", "clear_hold": true, "labels": ["frontend"], "title": "Export as CSV", "assignee": "none"})).await;
    let task = tasks::list(&t.st.db, &TaskFilter::default()).unwrap().remove(0);
    assert!(task.hold.is_none());
    assert_eq!(task.title, "Export as CSV");
    assert_eq!(task.labels.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["frontend"]);
    assert_eq!(t.ok("read_waiting", json!({})).await["count"], 0);
}

// HT-13 QA: the Inbox is gone. The Chief reads what waits for the user with read_waiting; read_inbox, its old name, still
// answers the same for a chat that calls it, but isn't offered. get_overview counts what waits as `waiting` (no `inbox`),
// and this computer's count in the list of computers (the field keeps its name `inbox`) is that same count.
#[tokio::test]
async fn read_waiting_lists_what_waits_and_read_inbox_answers_the_same() {
    let t = setup();
    t.project("Kade portal", "KADE");
    t.ok("create_task", json!({"project": "KADE", "title": "Export"})).await;
    t.ok("create_task", json!({"project": "KADE", "title": "Import"})).await;
    t.ok("update_task", json!({"task": "KADE-1", "hold": "needs_decision", "hold_reason": "Which format?"})).await;
    t.ok("ask_you", json!({"title": "KADE-2: who builds it?", "kind": "question", "tasks": ["KADE-2"], "body_md": "Nothing routes KADE-2."})).await;
    let waiting = t.ok("read_waiting", json!({})).await;
    assert_eq!(waiting["count"], 1, "{waiting}");
    assert_eq!(waiting["items"][0]["task"], "KADE-1");
    assert_eq!(waiting["waiting_items"].as_array().map(Vec::len), Some(1), "{waiting}");
    assert_eq!(t.ok("read_inbox", json!({})).await, waiting, "the old name answers the same");
}

#[tokio::test]
async fn get_overview_and_the_computers_count_say_how_many_things_wait() {
    let t = setup();
    t.project("Kade portal", "KADE");
    let overview = t.ok("get_overview", json!({})).await;
    assert!(overview.get("inbox").is_none(), "no inbox in the overview: {overview}");
    assert_eq!(overview["waiting"], 0, "{overview}");
    t.ok("create_task", json!({"project": "KADE", "title": "Export"})).await;
    t.ok("create_task", json!({"project": "KADE", "title": "Import"})).await;
    t.ok("create_task", json!({"project": "KADE", "title": "Docs"})).await;
    t.ok("update_task", json!({"task": "KADE-1", "hold": "needs_decision", "hold_reason": "Which format?"})).await;
    t.ok("update_task", json!({"task": "KADE-3", "hold": "blocked", "hold_reason": "No repository"})).await;
    t.ok("ask_you", json!({"title": "KADE-2: who builds it?", "kind": "question", "tasks": ["KADE-2"], "body_md": "Nothing routes KADE-2."})).await;
    // two held cards and one question
    let overview = t.ok("get_overview", json!({})).await;
    assert_eq!(overview["waiting"], 3, "{overview}");
    assert!(overview.get("inbox").is_none(), "{overview}");
    assert_eq!(gizai_lib::waiting::count(&t.st), Ok(3));
    let this = gizai_lib::remote::host_list(&t.st).into_iter().find(|h| h.state == "this").expect("this computer in the list");
    assert_eq!(this.inbox, 3, "this computer's count is what waits here");
    // the hold cleared: one less, in both
    t.ok("update_task", json!({"task": "KADE-3", "clear_hold": true})).await;
    assert_eq!(t.ok("get_overview", json!({})).await["waiting"], 2);
    assert_eq!(gizai_lib::remote::host_list(&t.st).into_iter().find(|h| h.state == "this").map(|h| h.inbox), Some(2));
}

#[test]
fn no_tool_the_chief_or_claude_desktop_is_offered_says_inbox() {
    for t in tools::catalog().iter().chain(tools::desktop_catalog().iter()) {
        let text = format!("{} {}", t.name, t.description).to_lowercase();
        assert!(!text.contains("inbox"), "{}: {}", t.name, t.description);
    }
    let waiting = tools::catalog().into_iter().find(|t| t.name == "read_waiting").expect("read_waiting is offered");
    assert!(waiting.description.starts_with("What waits for the user: "), "{}", waiting.description);
    assert!(waiting.read_only);
}

#[tokio::test]
async fn ambiguous_names_list_the_candidates() {
    let t = setup();
    t.project("Kade portal", "KADE");
    t.project("Fiets portal", "GFP");
    t.ok("create_client", json!({"name": "Portal Partners"})).await;
    let err = t.call("get_project", json!({"project": "portal"})).await.unwrap_err();
    assert!(err.contains("Kade portal") && err.contains("Fiets portal"), "{err}");
    assert!(err.contains("KADE") && err.contains("GFP"), "{err}");
    // an exact name wins over a partial one
    t.project("Portal", "PRT");
    assert_eq!(t.ok("get_project", json!({"project": "portal"})).await["project"]["key"], "PRT");
}

#[tokio::test]
async fn unknown_names_say_what_exists() {
    let t = setup();
    t.project("Kade portal", "KADE");
    let err = t.call("create_task", json!({"project": "Webshop", "title": "x"})).await.unwrap_err();
    assert!(err.contains("Webshop") && err.contains("Kade portal"), "{err}");
    let err = t.call("get_task", json!({"task": "KADE-99"})).await.unwrap_err();
    assert!(err.contains("KADE-99"), "{err}");
    let err = t.call("create_task", json!({"project": "KADE", "title": "x", "labels": ["urgent"]})).await.unwrap_err();
    assert!(err.contains("urgent") && err.contains("backend"), "{err}");
}

#[tokio::test]
async fn create_and_update_an_agent_and_pause_it() {
    let t = setup();
    // GA-49: wake-up and heartbeat are gone from the agent tools; an agent shows the columns it is on
    let r = t.ok("create_agent", json!({"name": "Frontend Agent", "role": "frontend", "monthly_budget_usd": 25})).await;
    assert_eq!(r["link"]["page"], "agent");
    assert_eq!(r["agent"]["columns"], json!(["To do", "In progress"]), "a builder lands on its role's usual columns");
    t.ok("update_agent", json!({"agent": "frontend agent", "model": "sonnet"})).await;
    let a = t.ok("get_agent", json!({"agent": "Frontend Agent"})).await;
    assert_eq!(a["agent"]["model"], "sonnet");
    assert_eq!(a["agent"]["columns"], json!(["To do", "In progress"]));
    assert!(a["agent"].get("wakeup").is_none() && a["agent"].get("heartbeat_minutes").is_none(), "{a}");
    assert_eq!(a["agent"]["monthly_budget_usd"], 25.0);
    assert!(a["agent"]["instructions_md"].as_str().unwrap().contains("Frontend Agent"));
    t.ok("set_agent_status", json!({"agent": "Frontend Agent", "status": "paused"})).await;
    let list = t.ok("list_agents", json!({})).await;
    let fe = list["agents"].as_array().unwrap().iter().find(|a| a["name"] == "Frontend Agent").unwrap().clone();
    assert_eq!(fe["status"], "paused");
    // the Team Lead can't hand the Chat page to another agent
    let m = team::agent(&t.st.db, r["link"]["id"].as_str().unwrap()).unwrap();
    assert!(!m.chat_enabled);
    assert!(team::chat_agent(&t.st.db).unwrap().unwrap().actor_id == t.lead);
}

#[tokio::test]
async fn a_columns_setup_and_the_workflow_read_back() {
    // GA-49: routing rules are gone; a column's agents, Auto or Manual and next column are set and read back.
    let t = setup();
    t.ok("create_agent", json!({"name": "Backend Agent", "role": "backend"})).await;
    t.ok("set_column", json!({"column": "Testing", "agents": ["Backend Agent"], "auto": false})).await;
    let w = t.ok("get_workflow", json!({})).await;
    assert_eq!(w["columns"].as_array().unwrap().len(), 7);
    let testing = w["columns"].as_array().unwrap().iter().find(|c| c["name"] == "Testing").cloned().unwrap();
    assert_eq!((&testing["agents"], &testing["start"], &testing["next"]), (&json!(["Backend Agent"]), &json!("manual"), &json!("Review")));
    assert!(w.get("rules").is_none(), "{w}");
}

#[tokio::test]
async fn docs_can_be_created_written_and_read() {
    let t = setup();
    t.project("Kade portal", "KADE");
    let r = t.ok("create_doc", json!({"project": "KADE", "title": "Requirements", "body_md": "# Requirements\n\nDrivers sign in."})).await;
    assert_eq!(r["link"]["page"], "doc");
    let d = t.ok("read_doc", json!({"doc": "Requirements"})).await;
    assert_eq!(d["doc"]["version"], 2);
    assert!(d["doc"]["body_md"].as_str().unwrap().contains("Drivers sign in."));
    t.ok("write_doc", json!({"doc": "Requirements", "project": "KADE", "body_md": "# Requirements\n\nVersion three."})).await;
    let d = t.ok("read_doc", json!({"doc": "requirements"})).await;
    assert_eq!(d["doc"]["version"], 3);
    assert_eq!(t.ok("list_docs", json!({"project": "KADE"})).await["docs"][0]["title"], "Requirements");
}

#[tokio::test]
async fn attach_file_takes_only_files_named_in_the_chat_or_inside_the_team_leads_copies_of_the_code() {
    let t = setup();
    t.project("Kade portal", "KADE");
    t.ok("create_task", json!({"project": "KADE", "title": "Export"})).await;
    let f = t._dir.path().join("brief.txt");
    std::fs::write(&f, "the brief").unwrap();
    let secret = t._dir.path().join("id_ed25519");
    std::fs::write(&secret, "key").unwrap();
    let thread = gizai_core::chat::create_thread(&t.st.db, &t.st.you_id, &t.lead, "Attach my brief").unwrap();
    gizai_core::chat::add_message(&t.st.db, gizai_core::chat::NewMessage { thread_id: thread.clone(), role: "user".into(),
        author_id: Some(t.st.you_id.clone()), body_md: Some(format!("Attach {} to KADE-1", f.display())), ..Default::default() }).unwrap();
    let r = tools::call_in(&t.st, &t.lead, Some(&thread), "attach_file", json!({"path": f.display().to_string(), "task": "KADE-1"})).await.unwrap();
    assert_eq!(r["file"]["name"], "brief.txt");
    let got = t.ok("get_task", json!({"task": "KADE-1"})).await;
    assert_eq!(got["files"][0]["name"], "brief.txt");
    // a file nobody named in this chat
    let e = tools::call_in(&t.st, &t.lead, Some(&thread), "attach_file", json!({"path": secret.display().to_string(), "task": "KADE-1"})).await.unwrap_err();
    assert!(e.contains("named in this chat"), "{e}");
    // without a chat, only files inside the Team Lead's copies of the code
    assert!(t.call("attach_file", json!({"path": f.display().to_string(), "task": "KADE-1"})).await.is_err());
    let repo = t._dir.path().join("kade");
    std::fs::create_dir_all(repo.join("docs")).unwrap();
    let git = |args: &[&str]| assert!(std::process::Command::new("git").args(args).current_dir(&repo).status().unwrap().success(), "git {args:?}");
    git(&["init", "-q", "-b", "main"]);
    std::fs::write(repo.join(".gitignore"), ".env\n").unwrap();
    std::fs::write(repo.join("docs/spec.md"), "# Spec").unwrap();
    git(&["add", "."]);
    git(&["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "-m", "init"]);
    std::fs::write(repo.join(".env"), "APP_KEY=secret\n").unwrap();
    t.ok("update_project", json!({"project": "KADE", "repo_path": repo.display().to_string()})).await;
    gizai_lib::code::startup(&t.st).await;
    let copy = t.st.data_dir.join("code/KADE");
    t.ok("attach_file", json!({"path": copy.join("docs/spec.md").display().to_string(), "task": "KADE-1"})).await;
    // the linked folder (in ~/Herd) isn't one of the copies: its .env, or any of its files, only when named in the chat
    assert!(!copy.join(".env").exists(), "the copy holds tracked files only");
    let env = repo.join(".env");
    let e = tools::call_in(&t.st, &t.lead, Some(&thread), "attach_file", json!({"path": env.display().to_string(), "task": "KADE-1"})).await.unwrap_err();
    assert!(e.contains("inside my copies of the projects' code"), "{e}");
    assert!(t.call("attach_file", json!({"path": repo.join("docs/spec.md").display().to_string(), "task": "KADE-1"})).await.is_err());
    gizai_core::chat::add_message(&t.st.db, gizai_core::chat::NewMessage { thread_id: thread.clone(), role: "user".into(),
        author_id: Some(t.st.you_id.clone()), body_md: Some(format!("Attach {} to KADE-1 too", env.display())), ..Default::default() }).unwrap();
    tools::call_in(&t.st, &t.lead, Some(&thread), "attach_file", json!({"path": env.display().to_string(), "task": "KADE-1"})).await.unwrap();
    // the checks before any of that
    assert!(tools::call_in(&t.st, &t.lead, Some(&thread), "attach_file", json!({"path": "/no/such/file.pdf", "task": "KADE-1"})).await.is_err());
    assert!(tools::call_in(&t.st, &t.lead, Some(&thread), "attach_file", json!({"path": f.display().to_string()})).await.unwrap_err().contains("task, project or client"));
}

#[tokio::test]
async fn writes_are_attributed_to_the_team_lead() {
    let t = setup();
    t.project("Kade portal", "KADE");
    let r = t.ok("create_task", json!({"project": "KADE", "title": "Export"})).await;
    let act = tasks::activity(&t.st.db, r["link"]["id"].as_str().unwrap()).unwrap();
    assert_eq!(act[0].actor_name.as_deref(), Some("Team Lead"));
}

#[tokio::test]
async fn list_tasks_filters_by_column_and_text() {
    let t = setup();
    t.project("Kade portal", "KADE");
    t.ok("create_task", json!({"project": "KADE", "title": "Export invoices", "column": "To do"})).await;
    t.ok("create_task", json!({"project": "KADE", "title": "Import drivers", "column": "Backlog"})).await;
    t.ok("create_task", json!({"project": "KADE", "title": "Old export", "column": "Done"})).await;
    let r = t.ok("list_tasks", json!({"column": "To do"})).await;
    assert_eq!(r["count"], 1);
    let r = t.ok("list_tasks", json!({"text": "export"})).await;
    assert_eq!(r["count"], 1, "done tasks are left out unless asked");
    let r = t.ok("list_tasks", json!({"text": "export", "include_done": true})).await;
    assert_eq!(r["count"], 2);
    assert_eq!(t.ok("get_overview", json!({})).await["tasks_by_column"]["Backlog"], 1);
}

#[tokio::test]
async fn people_can_be_listed_and_added() {
    let t = setup();
    t.ok("add_person", json!({"name": "Sanne Bakker", "email": "sanne@example.com"})).await;
    let p = t.ok("list_people", json!({})).await;
    assert!(p["people"].as_array().unwrap().iter().any(|x| x["name"] == "Sanne Bakker"));
    assert!(p["people"].as_array().unwrap().iter().any(|x| x["you"] == true));
}

#[tokio::test]
async fn the_chat_cannot_make_an_agent_that_skips_permissions() {
    let t = setup();
    let e = t.call("create_agent", json!({"name": "Root Agent", "role": "backend", "permission_mode": "bypassPermissions"})).await.unwrap_err();
    assert!(e.contains("bypassPermissions") && e.contains("agent form"), "{e}");
    for tools in [json!(["Bash"]), json!(["Bash(*)"]), json!(["Bash(:*)"]), json!(["Read", " bash "])] {
        let e = t.call("create_agent", json!({"name": "Shell Agent", "role": "backend", "allowed_tools": tools})).await.unwrap_err();
        assert!(e.contains("any command"), "{e}");
    }
    // GA-323: entries chat gives a new agent at once
    t.ok("create_agent", json!({"name": "Backend Agent", "role": "backend", "allowed_tools": ["Bash(git status:*)", "Bash(grep:*)"]})).await;
    let e = t.call("update_agent", json!({"agent": "Backend Agent", "permission_mode": "bypassPermissions"})).await.unwrap_err();
    assert!(e.contains("bypassPermissions"), "{e}");
    assert!(t.call("update_agent", json!({"agent": "Backend Agent", "allowed_tools": ["Bash"]})).await.is_err());
    assert_eq!(team::agent(&t.st.db, &resolve_agent(&t, "Backend Agent")).unwrap().permission_mode.as_deref(), Some("acceptEdits"));
}

fn resolve_agent(t: &T, name: &str) -> String {
    team::all_agents(&t.st.db).unwrap().into_iter().find(|(_, m)| m.name == name).unwrap().1.actor_id
}

// Linux and macOS only: Unix paths and $HOME.
#[cfg(unix)]
#[tokio::test]
async fn repo_paths_from_the_chat_must_be_git_repositories() {
    let t = setup();
    let home = std::env::var("HOME").unwrap();
    for bad in ["/".to_string(), home.clone(), t._dir.path().display().to_string()] {
        let e = t.call("create_project", json!({"name": "Bad", "repo_path": bad})).await.unwrap_err();
        assert!(e.contains("git repository"), "{bad}: {e}");
    }
    let repo = t._dir.path().join("kade");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    t.ok("create_project", json!({"name": "Kade portal", "key": "KADE", "repo_path": repo.display().to_string()})).await;
    let e = t.call("update_project", json!({"project": "KADE", "repo_path": "/"})).await.unwrap_err();
    assert!(e.contains("git repository"), "{e}");
    t.ok("update_project", json!({"project": "KADE", "repo_path": ""})).await; // clearing is fine
}

// Linux and macOS only: Claude Code's model list comes from the fake Claude Code, a shell script.
#[cfg(unix)]
#[tokio::test]
async fn agents_get_only_models_and_efforts_claude_code_offers() {
    let t = setup();
    let e = t.call("create_agent", json!({"name": "Frontend Agent", "role": "frontend", "model": "opus 5.5"})).await.unwrap_err();
    assert!(e.contains("opus 5.5") && e.contains("opus") && e.contains("sonnet"), "{e}");
    t.ok("create_agent", json!({"name": "Frontend Agent", "role": "frontend", "model": "opus", "effort": "xhigh"})).await;
    t.ok("update_agent", json!({"agent": "Frontend Agent", "model": "claude-sonnet-5-5"})).await;
    let e = t.call("update_agent", json!({"agent": "Frontend Agent", "model": "haiku", "effort": "max"})).await.unwrap_err();
    assert!(e.contains("Haiku") && e.contains("effort"), "{e}");
    let a = t.ok("get_agent", json!({"agent": "Frontend Agent"})).await;
    assert_eq!(a["agent"]["model"], "claude-sonnet-5-5");
    assert_eq!(a["agent"]["effort"], "xhigh", "an update keeps the effort it didn't name");
}

/// Adds coding CLIs in Settings and returns their ids by name (GA-3).
fn add_clis(t: &T, list: &[(&str, &str)]) -> std::collections::HashMap<String, String> {
    let clis: Vec<gizai_core::clis::Cli> = list.iter().map(|(name, kind)| gizai_core::clis::Cli { name: name.to_string(), kind: kind.to_string(),
        command: format!("/usr/bin/{kind}"), ..Default::default() }).collect();
    gizai_core::clis::save(&t.st.db, clis).unwrap().into_iter().map(|c| (c.name, c.id)).collect()
}

#[tokio::test]
async fn the_team_lead_can_put_agents_on_codex_or_gemini_by_name() {
    let t = setup();
    let ids = add_clis(&t, &[("Codex", "codex"), ("Gemini", "gemini"), ("Crush", "other")]);
    // Codex takes its own model names and efforts; Claude Code's list isn't asked. GA-352: Codex and Gemini don't keep an agent
    // to its allowed commands, so putting one there waits for the user's Approve
    t.approved("create_agent", json!({"name": "Codex Agent", "role": "backend", "runs_on": "codex", "model": "gpt-5-codex", "effort": "minimal"})).await;
    let m = team::agent(&t.st.db, &resolve_agent(&t, "Codex Agent")).unwrap();
    assert_eq!((m.adapter.as_deref(), m.model.as_deref(), m.effort.as_deref(), m.permission_mode.as_deref()),
               (Some(ids["Codex"].as_str()), Some("gpt-5-codex"), Some("minimal"), Some("workspace-write")));
    // by id works too
    t.approved("create_agent", json!({"name": "Gemini Agent", "role": "qa", "runs_on": ids["Gemini"], "permission_mode": "plan"})).await;
    assert_eq!(team::agent(&t.st.db, &resolve_agent(&t, "Gemini Agent")).unwrap().permission_mode.as_deref(), Some("plan"));
    let e = t.call("create_agent", json!({"name": "X", "role": "qa", "runs_on": "Cursor"})).await.unwrap_err();
    assert!(e.contains("no coding CLI called \"Cursor\"") && e.contains("Claude Code, Codex, Gemini, Crush"), "{e}");
    let e = t.call("create_agent", json!({"name": "X", "role": "qa", "runs_on": "Crush"})).await.unwrap_err();
    assert!(e.contains("Crush runs with its own permissions"), "{e}");
    let e = t.call("create_agent", json!({"name": "X", "role": "qa", "runs_on": "Gemini", "effort": "high"})).await.unwrap_err();
    assert!(e.contains("Gemini takes no effort level"), "{e}");
    let e = t.call("create_agent", json!({"name": "X", "role": "qa", "runs_on": "Codex", "permission_mode": "acceptEdits"})).await.unwrap_err();
    assert!(e.contains("unknown permission mode acceptEdits for Codex"), "{e}");
}

#[tokio::test]
async fn the_chat_cannot_unlock_codex_or_gemini_either() {
    let t = setup();
    add_clis(&t, &[("Codex", "codex"), ("Gemini", "gemini")]);
    for (cli, mode) in [("Codex", "danger-full-access"), ("Gemini", "yolo")] {
        let e = t.call("create_agent", json!({"name": "Root Agent", "role": "backend", "runs_on": cli, "permission_mode": mode})).await.unwrap_err();
        assert!(e.contains(mode) && e.contains("agent form"), "{e}");
    }
    t.approved("create_agent", json!({"name": "Codex Agent", "role": "backend", "runs_on": "Codex"})).await;
    let e = t.call("update_agent", json!({"agent": "Codex Agent", "permission_mode": "danger-full-access"})).await.unwrap_err();
    assert!(e.contains("danger-full-access"), "{e}");
    assert_eq!(team::agent(&t.st.db, &resolve_agent(&t, "Codex Agent")).unwrap().permission_mode.as_deref(), Some("workspace-write"));
}

// Linux and macOS only: Claude Code's model list comes from the fake Claude Code, a shell script.
#[cfg(unix)]
#[tokio::test]
async fn moving_an_agent_to_another_kind_of_cli_starts_from_that_clis_defaults() {
    let t = setup();
    let ids = add_clis(&t, &[("Codex", "codex"), ("Claude 2", "claude_code")]);
    // GA-352: dontAsk isn't stricter than Claude Code's usual acceptEdits, so it waits for the user's Approve
    t.approved("create_agent", json!({"name": "Backend Agent", "role": "backend", "model": "opus", "effort": "max", "permission_mode": "dontAsk"})).await;
    let id = resolve_agent(&t, "Backend Agent");
    // another Claude Code account keeps model, effort and mode
    t.ok("update_agent", json!({"agent": "Backend Agent", "runs_on": "Claude 2"})).await;
    let m = team::agent(&t.st.db, &id).unwrap();
    assert_eq!((m.adapter.as_deref(), m.model.as_deref(), m.effort.as_deref(), m.permission_mode.as_deref()),
               (Some(ids["Claude 2"].as_str()), Some("opus"), Some("max"), Some("dontAsk")));
    // Codex: Claude Code's model, effort and mode don't carry over (GA-352: the move waits for the user's Approve)
    t.approved("update_agent", json!({"agent": "Backend Agent", "runs_on": "Codex"})).await;
    let m = team::agent(&t.st.db, &id).unwrap();
    assert_eq!((m.adapter.as_deref(), m.model.as_deref(), m.effort.as_deref(), m.permission_mode.as_deref()),
               (Some(ids["Codex"].as_str()), None, None, Some("workspace-write")));
    // other changes keep it on Codex
    t.ok("update_agent", json!({"agent": "Backend Agent", "effort": "high", "title": "Backend"})).await;
    let m = team::agent(&t.st.db, &id).unwrap();
    assert_eq!((m.adapter.as_deref(), m.effort.as_deref()), (Some(ids["Codex"].as_str()), Some("high")));
    // and back to Claude Code: its model list is checked again
    let e = t.call("update_agent", json!({"agent": "Backend Agent", "runs_on": "Claude Code", "model": "opus 5.5"})).await.unwrap_err();
    assert!(e.contains("opus 5.5"), "{e}");
    t.ok("update_agent", json!({"agent": "Backend Agent", "runs_on": "Claude Code"})).await;
    let m = team::agent(&t.st.db, &id).unwrap();
    assert_eq!((m.adapter.as_deref(), m.permission_mode.as_deref(), m.effort.as_deref()), (Some("claude_code"), Some("acceptEdits"), None));
}

#[tokio::test]
async fn no_tool_reaches_a_terminal() {
    // GA-133: terminals are the window's only (contract CT). Gizai's MCP server offers this catalog to the Team Lead and
    // the agents' chat turns, and none of its tools, nor the code behind them, reaches AppState.terminals.
    for t in tools::catalog() {
        let all = format!("{} {} {}", t.name, t.description, t.input_schema).to_lowercase();
        assert!(!all.contains("terminal"), "{} mentions a terminal: {all}", t.name);
    }
    let t = setup();
    for name in ["terminal_list", "terminal_open", "terminal_attach", "terminal_input", "terminal_resize", "terminal_ack", "terminal_rename",
                 "terminal_close", "open_terminal", "run_in_terminal", "list_terminals"] {
        let e = t.call(name, json!({"folder": "/tmp", "id": "x", "data": "ls\n"})).await.unwrap_err();
        assert!(e.contains("unknown tool"), "{name}: {e}");
    }
    for (file, src) in [
        ("tools/read.rs", include_str!("../../src/tools/read.rs")),
        ("tools/write.rs", include_str!("../../src/tools/write.rs")), ("tools/memory.rs", include_str!("../../src/tools/memory.rs")),
        ("tools/merge.rs", include_str!("../../src/tools/merge.rs")), ("tools/preview.rs", include_str!("../../src/tools/preview.rs")),
        ("tools/resolve.rs", include_str!("../../src/tools/resolve.rs")), ("mcp.rs", include_str!("../../src/mcp.rs")),
        // HT-4: with the Chief in a terminal gone (GA-435's items went with it), these name no terminal either
        ("tools/mod.rs", include_str!("../../src/tools/mod.rs")), ("tools/apps.rs", include_str!("../../src/tools/apps.rs")),
        ("tools/desktop.rs", include_str!("../../src/tools/desktop.rs")),
        ("gizai-mcp", include_str!("../../../crates/gizai-mcp/src/lib.rs")),
    ] {
        assert!(!src.to_lowercase().contains("terminal"), "{file} reaches the terminals");
    }
    assert!(!std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src/tools/items.rs")).exists(), "HT-4: tools/items.rs is gone");
}

#[test]
fn the_agent_tools_offer_runs_on() {
    let cat = tools::catalog();
    for name in ["create_agent", "update_agent"] {
        let t = cat.iter().find(|t| t.name == name).unwrap();
        assert!(t.input_schema["properties"]["runs_on"].is_object(), "{name}");
    }
}

#[tokio::test]
async fn the_testing_switch_is_set_and_shown_by_the_task_tools() {
    // GA-32: on by default, off for a small fix, and the read tools say which.
    let t = setup();
    t.project("Kade portal", "KADE");
    let r = t.ok("create_task", json!({"project": "KADE", "title": "Export invoices"})).await;
    assert_eq!(r["task"]["testing"], true);
    let r = t.ok("create_task", json!({"project": "KADE", "title": "Fix a typo", "testing": false})).await;
    assert_eq!(r["task"]["testing"], false);
    assert!(!tasks::get(&t.st.db, r["link"]["id"].as_str().unwrap()).unwrap().testing);
    assert_eq!(t.ok("get_task", json!({"task": "KADE-2"})).await["task"]["testing"], false);
    let listed = t.ok("list_tasks", json!({})).await;
    let line = |id: &str| listed["tasks"].as_array().unwrap().iter().find(|x| x["task"] == id).cloned().unwrap_or_else(|| panic!("{listed}"));
    assert_eq!((line("KADE-1")["testing"].clone(), line("KADE-2")["testing"].clone()), (json!(true), json!(false)));
    // update_task changes only the switch when that is all it is given
    t.ok("update_task", json!({"task": "KADE-2", "testing": true})).await;
    assert_eq!(t.ok("get_task", json!({"task": "KADE-2"})).await["task"]["testing"], true);
    t.ok("update_task", json!({"task": "KADE-1", "testing": false})).await;
    let task = tasks::list(&t.st.db, &TaskFilter::default()).unwrap().into_iter().find(|x| x.identifier == "KADE-1").unwrap();
    assert_eq!((task.testing, task.title.as_str()), (false, "Export invoices"));
}

#[tokio::test]
async fn the_team_lead_adds_a_deploy_column_after_review_and_it_comes_in_manual_without_agents() {
    // GA-49: the seed has Deploy already; a column added from chat is Manual, with no agents and no next column, unless
    // the tool sets it up. Routing rules are gone.
    let t = setup();
    let r = t.ok("add_column", json!({"name": "Release", "after": "review", "category": "deploy"})).await;
    assert_eq!(r["columns"][5], "Release: Manual: press Run on a card and pick an agent", "{r}");
    let w = t.ok("get_workflow", json!({})).await;
    let names = |w: &Value| w["columns"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(names(&w), ["Backlog", "To do", "In progress", "Testing", "Review", "Release", "Deploy", "Done"]);
    let release = w["columns"].as_array().unwrap().iter().find(|c| c["name"] == "Release").cloned().unwrap();
    assert_eq!((&release["kind"], &release["agents"], &release["start"], &release["next"]), (&json!("deploy"), &json!([]), &json!("manual"), &Value::Null));
    let team_id = team::list(&t.st.db).unwrap()[0].id.clone();
    let state = team::get(&t.st.db, &team_id).unwrap().states.into_iter().find(|s| s.name == "Release").unwrap();
    assert_eq!((state.category.as_str(), state.auto, state.agent_ids.len(), state.next_state_id), ("deploy", false, 0, None));
    // a name in use is refused, and there is no routing rule tool any more
    let err = t.call("add_column", json!({"name": "deploy", "after": "Done", "category": "done"})).await.unwrap_err();
    assert!(err.contains("already has a column called deploy"), "{err}");
    let err = t.call("add_routing_rule", json!({"kind": "column", "match": "Deploy", "role": "devops"})).await.unwrap_err();
    assert!(err.contains("unknown tool"), "{err}");
    // other columns: a review column for people
    t.ok("add_column", json!({"name": "Staging", "after": "Review", "category": "review"})).await;
    let states = team::get(&t.st.db, &team_id).unwrap().states;
    assert_eq!(states.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Backlog", "To do", "In progress", "Testing", "Review", "Staging", "Release", "Deploy", "Done"]);
    let staging = states.iter().find(|s| s.name == "Staging").unwrap();
    assert_eq!((staging.auto, staging.agent_ids.len()), (false, 0));
}

#[tokio::test]
async fn create_agent_without_a_list_gives_the_roles_allowed_commands_and_update_never_changes_a_saved_list() {
    // GA-63: as the agent form starts a new agent; a list that is given is kept as given.
    use gizai_core::seed::role_tools;
    let t = setup();
    let tools_of = |name: &str| team::agent(&t.st.db, &resolve_agent(&t, name)).unwrap().allowed_tools;
    t.ok("create_agent", json!({"name": "Backend Agent", "role": "backend"})).await;
    t.ok("create_agent", json!({"name": "QA Agent", "role": " QA "})).await;
    t.ok("create_agent", json!({"name": "DevOps Agent", "role": "devops", "allowed_tools": []})).await;
    t.ok("create_agent", json!({"name": "Second Lead", "role": "lead"})).await;
    t.ok("create_agent", json!({"name": "Docs Agent", "role": "docs"})).await;
    // GA-323: a list chat gives a new agent at once (a command like Bash(make:*) waits for the user's Approve)
    t.ok("create_agent", json!({"name": "Reader Agent", "role": "backend", "allowed_tools": ["Bash(ls:*)", "Bash(git status:*)"]})).await;
    assert_eq!(tools_of("Backend Agent"), role_tools("backend"));
    assert!(tools_of("Backend Agent").contains(&"Bash(git push:*)".to_string()));
    assert_eq!(tools_of("QA Agent"), role_tools("qa"), "the role key is cleaned first");
    assert!(tools_of("QA Agent").contains(&"Bash(gh pr view:*)".to_string()));
    // GA-368: Hersir opens the pull request after QA's pass, so a new QA agent gets no gh pr create or gh pr edit
    assert!(!tools_of("QA Agent").iter().any(|t| t.contains("gh pr create") || t.contains("gh pr edit")), "{:?}", tools_of("QA Agent"));
    assert_eq!(tools_of("DevOps Agent"), role_tools("devops"), "an empty list is no list");
    assert_eq!(tools_of("Second Lead"), gizai_lib::runs::DEFAULT_TOOLS.map(String::from).to_vec());
    assert_eq!(tools_of("Docs Agent"), role_tools("backend"), "your own roles are builders");
    assert_eq!(tools_of("Reader Agent"), ["Bash(ls:*)", "Bash(git status:*)"]);
    // Its instructions are the role's too, unless given.
    let qa = team::agent(&t.st.db, &resolve_agent(&t, "QA Agent")).unwrap();
    assert_eq!(qa.instructions_md.as_deref(), Some(gizai_core::seed::role_template("qa").as_str()));
    // A saved list is never changed: not by another field, not by a role change.
    t.ok("update_agent", json!({"agent": "Reader Agent", "model": "sonnet"})).await;
    t.ok("update_agent", json!({"agent": "Reader Agent", "role": "qa"})).await;
    assert_eq!(tools_of("Reader Agent"), ["Bash(ls:*)", "Bash(git status:*)"]);
    // The tool says so.
    let cat = tools::catalog();
    let create = cat.iter().find(|d| d.name == "create_agent").unwrap();
    assert!(create.description.contains("role's instructions and allowed commands"), "{}", create.description);
    let field = create.input_schema["properties"]["allowed_tools"]["description"].as_str().unwrap();
    assert!(field.contains("Omit on create for its role's list") && !field.starts_with("Commands it may run without asking, like Bash(npm test:*); empty"), "{field}");
}

// ---- GA-262: one rule per allowed command, and no shells or interpreters from chat ----

const SENTENCE: &str = "isn't one rule: write each command as its own entry, like Bash(npm test:*).";

/// A builder the user made in the agent form (`team::add_agent`, what the form's command calls) with these allowed
/// commands. GA-323: the form saves any entry, while chat gives an agent a command it doesn't have only with the user's Approve.
fn form_agent(t: &T, name: &str, tools: &[&str]) -> String {
    let team_id = team::list(&t.st.db).unwrap()[0].id.clone();
    team::add_agent(&t.st.db, &t.st.you_id, &team_id, AgentInput { name: name.into(), role_key: "backend".into(),
        allowed_tools: tools.iter().map(|s| s.to_string()).collect(), ..Default::default() }).unwrap()
}

#[tokio::test]
async fn the_chat_saves_an_allowed_command_only_as_one_rule() {
    let t = setup();
    let id = form_agent(&t, "Backend Agent", &["Bash(git status:*)", "Bash(node:*)"]);
    let before = team::agent(&t.st.db, &id).unwrap();
    for bad in ["Bash(ls:*) Bash(*)", "Bash(a) b", "Bash(a,b)", "Bash(a(b))", "Bash(git status:*) Bash(git push:*)"] {
        let e = t.call("create_agent", json!({"name": "Other Agent", "role": "backend", "allowed_tools": ["Bash(npm test:*)", bad]})).await.unwrap_err();
        assert_eq!(e, format!("{bad} {SENTENCE}"));
        let e = t.call("update_agent", json!({"agent": "Backend Agent", "title": "Changed", "allowed_tools": ["Bash(git status:*)", bad]})).await
            .unwrap_err();
        assert_eq!(e, format!("{bad} {SENTENCE}"));
    }
    assert!(!team::all_agents(&t.st.db).unwrap().iter().any(|(_, m)| m.name == "Other Agent"), "a refused agent isn't made");
    let m = team::agent(&t.st.db, &id).unwrap();
    assert_eq!((&m.allowed_tools, &m.title), (&before.allowed_tools, &before.title), "nothing changed");
    assert_eq!(m.allowed_tools, ["Bash(git status:*)", "Bash(node:*)"]);
    t.ok("update_agent", json!({"agent": "Backend Agent", "allowed_tools": ["Bash(git status:*)", "Bash(grep:*)"]})).await;
    assert_eq!(team::agent(&t.st.db, &id).unwrap().allowed_tools, ["Bash(git status:*)", "Bash(grep:*)"]);
    // an entry without its closing parenthesis keeps the "only commands" refusal
    let e = t.call("update_agent", json!({"agent": "Backend Agent", "allowed_tools": ["Bash(git status:*"]})).await.unwrap_err();
    assert!(e.contains("takes only commands"), "{e}");
}

/// What the card names: shells, interpreters and commands that run the command after them.
const SHELLS: [&str; 28] = ["bash", "sh", "zsh", "fish", "dash", "ksh", "csh", "tcsh", "pwsh", "powershell", "cmd", "env", "sudo", "doas", "su",
                            "eval", "exec", "xargs", "nohup", "timeout", "nice", "python", "python3", "perl", "ruby", "deno", "bun", "osascript"];

#[tokio::test]
async fn the_chat_gives_no_agent_a_shell_an_interpreter_or_a_path_and_changes_nothing() {
    let t = setup();
    let mine = ["Bash(git status:*)", "Bash(node:*)"];
    let id = form_agent(&t, "Backend Agent", &mine);
    let before = team::agent(&t.st.db, &id).unwrap();
    let card = ["Bash(bash:*)", "Bash(sh -c:*)", "Bash(python3:*)", "Bash(env:*)", "Bash(sudo:*)", "Bash(/bin/sh:*)"];
    let listed: Vec<String> = SHELLS.iter().map(|w| format!("Bash({w}:*)")).collect();
    let more = ["Bash(sh)", "Bash(bash -c 'id':*)", "Bash(BASH:*)", "Bash(python3.12:*)", "Bash(bash.exe:*)", "Bash(*sh:*)", "Bash(./run.sh:*)",
                "Bash(~/bin/x:*)", "Bash(\"bash\":*)", "Bash(FOO=1 bash:*)", "Bash($SHELL:*)", "Bash(sudo npm test:*)"];
    for bad in card.iter().copied().chain(listed.iter().map(String::as_str)).chain(more) {
        let tools: Vec<&str> = mine.iter().copied().chain([bad]).collect();
        let e = t.call("update_agent", json!({"agent": "Backend Agent", "title": "Changed", "allowed_tools": tools})).await.unwrap_err();
        assert!(e.starts_with(&format!("{bad} can't be given from chat: ")) && e.contains("agent form") && e.ends_with("Nothing changed."), "{bad}: {e}");
        let e = t.call("create_agent", json!({"name": "Shell Agent", "role": "backend", "allowed_tools": [bad]})).await.unwrap_err();
        assert!(e.contains("can't be given from chat") && e.contains("agent form"), "{bad}: {e}");
    }
    assert!(!team::all_agents(&t.st.db).unwrap().iter().any(|(_, m)| m.name == "Shell Agent"), "a refused agent isn't made");
    let m = team::agent(&t.st.db, &id).unwrap();
    assert_eq!((&m.allowed_tools, &m.title), (&before.allowed_tools, &before.title), "nothing changed");
    assert_eq!(m.allowed_tools, mine);

    // its current list (which has Bash(node:*)) plus Bash(grep:*), which chat gives at once (GA-323), saves
    t.ok("update_agent", json!({"agent": "Backend Agent", "allowed_tools": ["Bash(git status:*)", "Bash(node:*)", "Bash(grep:*)"]})).await;
    assert_eq!(team::agent(&t.st.db, &id).unwrap().allowed_tools, ["Bash(git status:*)", "Bash(node:*)", "Bash(grep:*)"]);

    // the agent form is unchanged: the user adds a shell there, and then the chat may keep it in the list
    let input = AgentInput { name: m.name.clone(), role_key: "backend".into(), adapter: m.adapter.clone().unwrap_or_default(),
                             allowed_tools: vec!["Bash(git status:*)".into(), "Bash(python3:*)".into()], ..Default::default() };
    team::update_agent(&t.st.db, &t.st.you_id, &id, input).unwrap();
    t.ok("update_agent", json!({"agent": "Backend Agent", "allowed_tools": ["Bash(git status:*)", "Bash(python3:*)", "Bash(jq:*)"]})).await;
    assert_eq!(team::agent(&t.st.db, &id).unwrap().allowed_tools, ["Bash(git status:*)", "Bash(python3:*)", "Bash(jq:*)"]);
    // but not another one it doesn't have
    let e = t.call("update_agent", json!({"agent": "Backend Agent", "allowed_tools": ["Bash(python3:*)", "Bash(perl:*)"]})).await.unwrap_err();
    assert!(e.starts_with("Bash(perl:*) can't be given from chat"), "{e}");

    // its role's default list has it: Bash(./vendor/bin/*) is a path, and on a builder's list, so it isn't refused as a path;
    // GA-323: but the agent doesn't have it, so the call waits for the user's Approve (outside a chat it can't wait, and
    // nothing changes)
    let e = t.call("create_agent", json!({"name": "PHP Agent", "role": "backend", "allowed_tools": ["Bash(./vendor/bin/*)", "Bash(composer:*)"]}))
        .await.unwrap_err();
    assert!(e.starts_with("create_agent wasn't run: Bash(./vendor/bin/*) and Bash(composer:*) are new for PHP Agent"), "{e}");
    let e = t.call("update_agent", json!({"agent": "Backend Agent", "allowed_tools": ["Bash(git status:*)", "Bash(./vendor/bin/*)"]})).await
        .unwrap_err();
    assert!(e.starts_with("update_agent wasn't run: Bash(./vendor/bin/*) is new for Backend Agent"), "{e}");
    assert!(!team::all_agents(&t.st.db).unwrap().iter().any(|(_, m)| m.name == "PHP Agent"));
    assert_eq!(team::agent(&t.st.db, &id).unwrap().allowed_tools, ["Bash(git status:*)", "Bash(python3:*)", "Bash(jq:*)"]);
}
