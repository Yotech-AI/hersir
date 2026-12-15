// Linux and macOS only: these tests run shell or Python scripts as fake programs, which Windows can't start.
#![cfg(unix)]
// GA-41, end to end with the fake Claude Code: files added to a chat message (the + button or a drop) are stored with
// the message, copied into the Team Lead's own folder (its working folder in chat, which its file tools read) and named
// in the turn's prompt with that path; the Team Lead can read them and attach one to a task when asked. In a new chat
// and an existing one, and for a message queued while it answers. A file that can't be added stops the send.
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gizai_core::model::*;
use gizai_core::{chat, files, projects, tasks, team};
use gizai_lib::runs::Note;
use gizai_lib::{AppState, chat as app_chat, mcp, tools};
use serde_json::{Value, json};

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat.py");

/// The shim binary: target/debug/hersir-mcp, which the crate gizai-mcp builds (built by `cargo test --workspace`; built here when missing).
fn shim() -> PathBuf {
    static BUILT: std::sync::Once = std::sync::Once::new();
    let path = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../target/debug/hersir-mcp"));
    BUILT.call_once(|| {
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let ok = std::process::Command::new(cargo).args(["build", "-q", "-p", "gizai-mcp"])
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/..")).status().map(|s| s.success()).unwrap_or(false);
        assert!(ok && path.is_file(), "could not build hersir-mcp (the crate gizai-mcp)");
    });
    path
}

struct T {
    st: AppState,
    lead: String,
    task: String,
    dir: tempfile::TempDir,
    _server: tokio::task::JoinHandle<()>,
}

async fn setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::open_state(dir.path().join("data"), Arc::new(|_: Note| {})).unwrap();
    st.mcp_socket = st.data_dir.join("mcp.sock");
    st.mcp_shim = Some(shim());
    gizai_core::settings::set(&st.db, "claude_bin", &FAKE.to_string()).unwrap();
    let p = projects::create(&st.db, &st.you_id, ProjectInput { name: "Kade portal".into(), key: "KADE".into(), ..Default::default() }).unwrap();
    let task = tasks::create(&st.db, &st.you_id, TaskInput { project_id: p, title: "Spec review".into(), ..Default::default() }).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let lead = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    let server = mcp::start(&st).unwrap();
    T { st, lead, task, dir, _server: server }
}

impl T {
    /// A file on this computer, outside Gizai's folder (like ~/Downloads).
    fn file(&self, name: &str, body: &str) -> String {
        let d = self.dir.path().join("downloads");
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join(name);
        std::fs::write(&p, body).unwrap();
        p.display().to_string()
    }
    async fn send(&self, thread: Option<String>, text: &str, files: Vec<String>) -> (String, app_chat::TurnSummary) {
        let (id, done) = app_chat::send_with_files(&self.st, thread, text.into(), None, files, None).await.unwrap();
        let s = tokio::time::timeout(std::time::Duration::from_secs(30), done).await.expect("turn finished").unwrap();
        (id, s)
    }
    fn calls(&self) -> Vec<Value> {
        std::fs::read_to_string(self.st.data_dir.join("chat/fake-calls.jsonl")).unwrap_or_default()
            .lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }
    /// HT-46: the task's files, once it has `n` (a Coordinator's turn attaches them; at most 30 s).
    async fn until_files(&self, n: usize) -> Vec<FileRow> {
        for _ in 0..1200 {
            let on = files::list(&self.st.db, "task", &self.task).unwrap();
            if on.len() >= n {
                return on;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        let project = tasks::get(&self.st.db, &self.task).unwrap().project_id.unwrap();
        let said: Vec<(String, Option<String>, Option<Value>)> = gizai_core::coordinator::thread_id(&self.st.db, &project).unwrap()
            .map(|th| chat::messages(&self.st.db, &th).unwrap().into_iter().map(|m| (m.role, m.body_md, m.tool)).collect()).unwrap_or_default();
        panic!("the task never got {n} files: {:?}; its Coordinator's thread: {said:?}", files::list(&self.st.db, "task", &self.task).unwrap())
    }
    fn last_answer(&self, thread: &str) -> String {
        chat::messages(&self.st.db, thread).unwrap().into_iter().filter(|m| m.role == "agent").last().and_then(|m| m.body_md).unwrap_or_default()
    }
}

fn names(fs: &[FileRow]) -> Vec<&str> {
    fs.iter().map(|f| f.name.as_str()).collect()
}

#[tokio::test]
async fn a_new_chat_carries_the_files_and_the_team_lead_reads_its_copies_in_its_own_folder() {
    let t = setup().await;
    let (spec, notes) = (t.file("spec.md", "the spec"), t.file("notes 1.txt", "some notes"));
    let (thread, s) = t.send(None, "FAKE_READ_FILES What do these say?", vec![spec.clone(), notes.clone()]).await;
    assert_eq!(s.status, "succeeded", "{s:?}");

    // saved with the message, also when the chat is read again
    let msgs = chat::messages(&t.st.db, &thread).unwrap();
    assert_eq!(msgs[0].body_md.as_deref(), Some("FAKE_READ_FILES What do these say?"));
    assert_eq!(names(&msgs[0].files), ["spec.md", "notes 1.txt"]);

    // a copy of each in the Team Lead's folder, which is its working folder in chat
    let lead_dir = t.st.data_dir.join("lead");
    let copies: Vec<PathBuf> = msgs[0].files.iter().map(|f| app_chat::lead_file_path(&t.st, f)).collect();
    for (c, body) in copies.iter().zip(["the spec", "some notes"]) {
        assert!(c.starts_with(&lead_dir), "{}", c.display());
        assert_eq!(std::fs::read_to_string(c).unwrap(), body);
    }
    let call = &t.calls()[0];
    assert_eq!(Path::new(call["cwd"].as_str().unwrap()).canonicalize().unwrap(), lead_dir.canonicalize().unwrap());
    let argv: Vec<String> = serde_json::from_value(call["argv"].clone()).unwrap();
    // HT-17: on your CLI's own setup, not restricted
    assert!(!argv.contains(&"--restricted".to_string()) && argv.contains(&"--permission-prompt-tool".to_string()), "{argv:?}");

    // the prompt names each file and where to read it; not the path it was added from
    let prompt = call["prompt"].as_str().unwrap();
    // HT-46: the Chief hands them on in hand_to_coordinator's files; attach_file is the Coordinator's now
    assert!(prompt.contains("FAKE_READ_FILES What do these say?\n\n(Files added to this message, copied into your folder so you can read them; \
                             hand_to_coordinator's files take these paths:)"), "{prompt}");
    assert!(prompt.contains(&format!("\n- spec.md: {}", copies[0].display())), "{prompt}");
    assert!(prompt.contains(&format!("\n- notes 1.txt: {}", copies[1].display())), "{prompt}");
    assert!(!prompt.contains(&spec), "{prompt}");
    // and it read them there
    assert_eq!(t.last_answer(&thread), "Read: the spec | some notes");
    // the system prompt says what hersir: links and added files are
    let sys = &argv[argv.iter().position(|a| a == "--append-system-prompt").unwrap() + 1];
    assert!(sys.contains("[GA-12 - Fix the login](hersir:task/GA-12)") && sys.contains("Pass those paths in hand_to_coordinator's files"), "{sys}");
    assert!(!sys.contains("attach_file takes those paths"), "HT-46: {sys}");
    // GA-434: hersir: for a project, a client and the rest too, and never a gizai: link
    assert!(sys.contains("(hersir:project/GA)") && sys.contains("(hersir:client/<id>)") && sys.contains("the same for agent, person and doc"), "{sys}");
    assert!(!sys.contains("gizai:"), "{sys}");
}

#[tokio::test]
async fn a_message_of_files_only_is_sent_and_the_next_message_in_the_chat_takes_files_too() {
    let t = setup().await;
    let (thread, s) = t.send(None, "  ", vec![t.file("a.txt", "A"), t.file("b.txt", "B")]).await;
    assert_eq!(s.status, "succeeded", "{s:?}");
    assert_eq!(chat::get_thread(&t.st.db, &thread).unwrap().title, chat::WITH_THE_CHIEF, "HT-6: the chat isn't named after its first message");
    let prompt = t.calls()[0]["prompt"].as_str().unwrap().to_string();
    assert!(prompt.contains("(Files added to this message") && prompt.contains("\n- a.txt: ") && prompt.contains("\n- b.txt: "), "{prompt}");

    // the next message in the same chat, with a file of its own: only that one is named in its turn
    let (again, s) = t.send(Some(thread.clone()), "FAKE_READ_FILES and this one", vec![t.file("c.txt", "C")]).await;
    assert_eq!((again.as_str(), s.status.as_str()), (thread.as_str(), "succeeded"));
    let prompt = t.calls()[1]["prompt"].as_str().unwrap().to_string();
    assert!(prompt.contains("\n- c.txt: ") && !prompt.contains("\n- a.txt: "), "{prompt}");
    assert_eq!(t.last_answer(&thread), "Read: C");
    let users: Vec<Vec<String>> = chat::messages(&t.st.db, &thread).unwrap().into_iter().filter(|m| m.role == "user")
        .map(|m| m.files.into_iter().map(|f| f.name).collect()).collect();
    assert_eq!(users, [vec!["a.txt", "b.txt"], vec!["c.txt"]]);
    // no text and no files is still refused
    assert!(app_chat::send_with_files(&t.st, Some(thread), " ".into(), None, vec![], None).await.is_err());
}

#[tokio::test]
async fn a_folder_or_a_missing_file_stops_the_send_and_says_which() {
    let t = setup().await;
    let folder = t.dir.path().join("photos");
    std::fs::create_dir_all(&folder).unwrap();
    let e = app_chat::send_with_files(&t.st, None, "see".into(), None, vec![t.file("ok.txt", "ok"), folder.display().to_string()], None).await
        .err().expect("refused");
    assert!(e.contains("photos is a folder, not a file"), "{e}");
    assert!(chat::list_threads(&t.st.db).unwrap().is_empty(), "no chat was started");
    let e = app_chat::send_with_files(&t.st, None, "see".into(), None, vec![t.dir.path().join("gone.pdf").display().to_string()], None).await
        .err().expect("refused");
    assert!(e.contains("gone.pdf"), "{e}");
    assert!(t.calls().is_empty(), "Claude Code never started");
}

#[tokio::test]
async fn a_message_sent_during_an_answer_keeps_its_files_and_the_next_turn_names_them_when_the_answer_didnt_read_it() {
    // HT-63: it goes into the answer under way at once, with its files; this fake doesn't read it, so it goes as the next answer
    let t = setup().await;
    let (thread, done) = app_chat::send_with_files(&t.st, None, "FAKE_CHAT_WAIT first".into(), None, vec![], None).await.unwrap();
    let waiting = t.st.data_dir.join("chat/fake-waiting");
    for _ in 0..200 {
        if waiting.exists() { break; }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    assert!(waiting.exists(), "the fake never started waiting");
    let (_, h) = app_chat::send_with_files(&t.st, Some(thread.clone()), "FAKE_READ_FILES meanwhile".into(), None, vec![t.file("late.txt", "late")], None)
        .await.unwrap();
    assert_eq!(h.await.unwrap().status, "sent");
    let shown = chat::messages(&t.st.db, &thread).unwrap().into_iter().filter(|m| m.role == "user").collect::<Vec<_>>();
    assert_eq!(shown.len(), 2, "it shows in the chat at once");
    assert_eq!((shown[1].body_md.as_deref(), names(&shown[1].files)), (Some("FAKE_READ_FILES meanwhile"), vec!["late.txt"]));
    assert!(chat::queue(&t.st.db, &thread).unwrap().is_empty());

    std::fs::write(t.st.data_dir.join("chat/fake-go"), "").unwrap();
    let s = tokio::time::timeout(std::time::Duration::from_secs(30), done).await.expect("both answers done").unwrap();
    assert_eq!(s.status, "succeeded", "{s:?}");
    let calls = t.calls();
    assert_eq!(calls.len(), 2);
    assert!(!calls[0]["prompt"].as_str().unwrap().contains("Files added"), "{}", calls[0]["prompt"]);
    assert!(calls[1]["prompt"].as_str().unwrap().contains("\n- late.txt: "), "{}", calls[1]["prompt"]);
    assert_eq!(t.last_answer(&thread), "Read: late");
    let sent = chat::messages(&t.st.db, &thread).unwrap().into_iter().filter(|m| m.role == "user").collect::<Vec<_>>();
    assert_eq!(names(&sent[1].files), ["late.txt"], "the sent message shows its files");
    assert!(chat::queue(&t.st.db, &thread).unwrap().is_empty());
}

#[tokio::test]
async fn attach_this_to_a_task_works_for_an_added_file_but_only_in_its_own_chat() {
    let t = setup().await;
    let ident = tasks::get(&t.st.db, &t.task).unwrap().identifier;
    let (thread, s) = t.send(None, &format!("FAKE_ATTACH_TO {ident} Attach this to {ident}"), vec![t.file("contract.pdf", "%PDF")]).await;
    assert_eq!(s.status, "succeeded", "{s:?}");
    let tool = chat::messages(&t.st.db, &thread).unwrap().into_iter().find(|m| m.role == "tool").expect("a tool call");
    assert_eq!(tool.tool_name.as_deref(), Some("mcp__hersir__attach_file"));
    let call = tool.tool.unwrap();
    // HT-46: from the Chief's chat turn attach_file is the Coordinator's now: refused, and nothing is attached
    assert_eq!(call["isError"], true, "{call}");
    assert_eq!(call["result"], "attach_file is the Coordinator's now: hand the request to the project's Coordinator with hand_to_coordinator.");
    assert!(files::list(&t.st.db, "task", &t.task).unwrap().is_empty());

    // the Team Lead's copy isn't named in another chat, nor in a task run: there it is refused
    let copy = app_chat::lead_file_path(&t.st, &chat::messages(&t.st.db, &thread).unwrap()[0].files[0]).display().to_string();
    let other = chat::create_thread(&t.st.db, &t.st.you_id, &t.lead, "Another chat").unwrap();
    let e = tools::call_in(&t.st, &t.lead, Some(&other), "attach_file", json!({"path": copy, "task": ident})).await.unwrap_err();
    assert!(e.contains("one you added to a message here"), "{e}");
    assert!(tools::call_in(&t.st, &t.lead, None, "attach_file", json!({"path": copy, "task": ident})).await.is_err());
    // and in its own chat, called by Hersir rather than from an answer, it works
    tools::call_in(&t.st, &t.lead, Some(&thread), "attach_file", json!({"path": copy, "task": ident})).await.unwrap();
    assert_eq!(names(&files::list(&t.st.db, "task", &t.task).unwrap()), ["contract.pdf"]);
}

#[tokio::test]
async fn a_link_from_the_picker_reaches_the_team_lead_in_the_message_and_its_target_looks_the_item_up() {
    let t = setup().await;
    let ident = tasks::get(&t.st.db, &t.task).unwrap().identifier;
    let client = gizai_core::clients::create(&t.st.db, &t.st.you_id, ClientInput { name: "Spoorwegmuseum".into(), ..Default::default() }).unwrap();
    let text = format!("What about [{ident} - Spec review](gizai:task/{ident}), [Kade portal](gizai:project/KADE) and [Spoorwegmuseum](gizai:client/{client})?");
    let (thread, s) = t.send(None, &text, vec![]).await;
    assert_eq!(s.status, "succeeded", "{s:?}");
    assert_eq!(chat::messages(&t.st.db, &thread).unwrap()[0].body_md.as_deref(), Some(text.as_str()));
    let prompt = t.calls()[0]["prompt"].as_str().unwrap().to_string();
    assert!(prompt.ends_with(&text), "{prompt}");
    // what comes after the slash is what the gizai tools take
    let task = tools::call_in(&t.st, &t.lead, Some(&thread), "get_task", json!({"task": ident})).await.unwrap();
    assert_eq!(task["task"]["title"], "Spec review", "{task}");
    let project = tools::call_in(&t.st, &t.lead, Some(&thread), "get_project", json!({"project": "KADE"})).await.unwrap();
    assert_eq!(project["project"]["name"], "Kade portal", "{project}");
    let found = tools::call_in(&t.st, &t.lead, Some(&thread), "get_client", json!({"client": client})).await.unwrap();
    assert_eq!(found["client"]["name"], "Spoorwegmuseum", "{found}");
}

#[tokio::test]
async fn the_team_lead_reads_a_projects_files_at_the_paths_get_project_gives_and_its_prompt_says_so() {
    // GA-207: get_project over MCP, in a chat answer, gives the path of a copy in the Team Lead's folder for each file on
    // the project, and it reads the file there.
    let t = setup().await;
    let p = projects::list(&t.st.db).unwrap().into_iter().find(|p| p.key == "KADE").unwrap().id;
    let plan = t.file("Adviesplan deel 1.md", "# Adviesplan\n\nhet datamodel");
    let plan = files::add_from_path(&t.st.db, &t.st.you_id, &t.st.data_dir, "project", &p, Path::new(&plan)).unwrap();
    let (thread, s) = t.send(None, "FAKE_GET_PROJECT KADE FAKE_READ_FILES What does the Adviesplan say?", vec![]).await;
    assert_eq!(s.status, "succeeded", "{s:?}");
    let tool = chat::messages(&t.st.db, &thread).unwrap().into_iter().find(|m| m.role == "tool").expect("a tool call");
    assert_eq!(tool.tool_name.as_deref(), Some("mcp__hersir__get_project"));
    let copy = app_chat::lead_file_path(&t.st, &plan);
    assert!(copy.starts_with(t.st.data_dir.join("lead")) && copy.is_file(), "{}", copy.display());
    assert_eq!(t.last_answer(&thread), "Read: # Adviesplan\n\nhet datamodel");

    // the system prompt has the card's line, word for word, right after the one on files added to a message
    let call = &t.calls()[0];
    let argv: Vec<String> = serde_json::from_value(call["argv"].clone()).unwrap();
    let sys = &argv[argv.iter().position(|a| a == "--append-system-prompt").unwrap() + 1];
    let lines: Vec<&str> = sys.lines().collect();
    let at = lines.iter().position(|l| l.starts_with("- Files ") && l.contains(" adds to a message are named after it")).expect("the chat files line");
    assert_eq!(lines[at + 1], "- Files on a project, task or client: get_project, get_task and get_client give each one's path in your folder: read them there.",
               "{sys}");
}

/// A pasted image as Hersir saves it (`pasted::save_png`, what `paste_clipboard_image` does with the clipboard's image),
/// `w` by `h` with pixels that differ, named for `later_s` seconds from now: its path and its pixels.
fn pasted_png(t: &T, w: u32, h: u32, later_s: i64) -> (PathBuf, Vec<u8>) {
    let rgba: Vec<u8> = (0..w * h * 4).map(|i| (i % 251) as u8).collect();
    (gizai_lib::pasted::save_png(&t.st.data_dir, &rgba, w, h, gizai_core::ids::now_ms() + later_s * 1000).unwrap(), rgba)
}

/// Decodes a PNG file: its width, height and RGBA pixels.
fn png_at(p: &Path) -> (u32, u32, Vec<u8>) {
    let img = image::load_from_memory_with_format(&std::fs::read(p).unwrap(), image::ImageFormat::Png).unwrap().into_rgba8();
    (img.width(), img.height(), img.into_raw())
}

#[tokio::test]
async fn a_pasted_image_alone_is_sent_and_the_chief_gets_a_png_of_the_same_size() {
    // GA-304 QA: a message of only an image pasted into the text box. The message keeps the file, and the Chief's copy in
    // its folder is that PNG with the copied image's width and height, also once the pasted folder is gone.
    let t = setup().await;
    let (pasted, rgba) = pasted_png(&t, 64, 48, 0);
    let name = pasted.file_name().unwrap().to_string_lossy().into_owned();
    assert!(pasted.starts_with(t.st.data_dir.join("pasted")), "{}", pasted.display());
    let (thread, s) = t.send(None, "", vec![pasted.display().to_string()]).await;
    assert_eq!(s.status, "succeeded", "{s:?}");

    let msgs = chat::messages(&t.st.db, &thread).unwrap();
    assert_eq!(names(&msgs[0].files), [name.as_str()]);
    assert_eq!(msgs[0].files[0].mime.as_deref(), Some("image/png"));
    let copy = app_chat::lead_file_path(&t.st, &msgs[0].files[0]);
    assert!(copy.starts_with(t.st.data_dir.join("lead")), "{}", copy.display());
    let prompt = t.calls()[0]["prompt"].as_str().unwrap().to_string();
    assert!(prompt.contains(&format!("\n- {name}: {}", copy.display())), "{prompt}");

    // sending copied it: the message's file and the Chief's copy stay when Hersir removes the pasted folder
    std::fs::remove_dir_all(pasted.parent().unwrap()).unwrap();
    assert_eq!(png_at(&copy), (64, 48, rgba.clone()));
    assert_eq!(png_at(&files::blob_path(&t.st.data_dir, &msgs[0].files[0].sha256)), (64, 48, rgba));
}

#[tokio::test]
async fn a_pasted_image_goes_with_a_message_sent_while_the_chief_answers_also_with_no_text() {
    // GA-304 QA: while the Chief answers, a message with a pasted image (one with text, one of only the image) is queued
    // with it, and the next turn names it. HT-63: it goes into that answer at once, with its image; this fake doesn't read
    // it, so the next answer names it.
    let t = setup().await;
    let (thread, done) = app_chat::send_with_files(&t.st, None, "FAKE_CHAT_WAIT first".into(), None, vec![], None).await.unwrap();
    let waiting = t.st.data_dir.join("chat/fake-waiting");
    for _ in 0..200 {
        if waiting.exists() { break; }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    assert!(waiting.exists(), "the fake never started waiting");
    let (a, _) = pasted_png(&t, 30, 20, 0);
    let (b, b_rgba) = pasted_png(&t, 7, 300, 2);
    let (a_name, b_name) = (a.file_name().unwrap().to_string_lossy().into_owned(), b.file_name().unwrap().to_string_lossy().into_owned());
    let (_, h) = app_chat::send_with_files(&t.st, Some(thread.clone()), "see this".into(), None, vec![a.display().to_string()], None)
        .await.unwrap();
    assert_eq!(h.await.unwrap().status, "sent");
    let (_, h) = app_chat::send_with_files(&t.st, Some(thread.clone()), "".into(), None, vec![b.display().to_string()], None)
        .await.unwrap();
    assert_eq!(h.await.unwrap().status, "sent");
    assert!(chat::queue(&t.st.db, &thread).unwrap().is_empty());
    let shown: Vec<_> = chat::messages(&t.st.db, &thread).unwrap().into_iter().filter(|m| m.role == "user").skip(1).collect();
    assert_eq!(shown.len(), 2, "both show in the chat at once: {shown:?}");
    assert_eq!((shown[0].body_md.as_deref(), names(&shown[0].files)), (Some("see this"), vec![a_name.as_str()]));
    assert_eq!((shown[1].body_md.as_deref().unwrap_or_default(), names(&shown[1].files)), ("", vec![b_name.as_str()]));
    // the sent message holds its own copy: the pasted folders can go
    std::fs::remove_dir_all(a.parent().unwrap()).unwrap();
    std::fs::remove_dir_all(b.parent().unwrap()).unwrap();

    std::fs::write(t.st.data_dir.join("chat/fake-go"), "").unwrap();
    let s = tokio::time::timeout(std::time::Duration::from_secs(30), done).await.expect("the answers done").unwrap();
    assert_eq!(s.status, "succeeded", "{s:?}");
    let calls = t.calls();
    let rest: String = calls[1..].iter().map(|c| c["prompt"].as_str().unwrap().to_string()).collect();
    assert!(rest.contains(&format!("\n- {a_name}: ")) && rest.contains(&format!("\n- {b_name}: ")), "{rest}");
    let sent: Vec<_> = chat::messages(&t.st.db, &thread).unwrap().into_iter().filter(|m| m.role == "user").collect();
    let with_b = sent.iter().find(|m| m.files.iter().any(|f| f.name == b_name)).expect("the message of only the image");
    assert_eq!(png_at(&app_chat::lead_file_path(&t.st, &with_b.files[0])), (7, 300, b_rgba));
    assert!(chat::queue(&t.st.db, &thread).unwrap().is_empty());
}

// ---- GA-310 QA: a Word, Excel, PowerPoint, OpenDocument or RTF file added to a message comes with its readable copy ----

use super::office_docs::{damaged_xlsx, docx, docx_md, locked_docx};

impl T {
    /// A file with `body` on this computer, outside Hersir's folder.
    fn file_bytes(&self, name: &str, body: &[u8]) -> String {
        let d = self.dir.path().join("downloads");
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join(name);
        std::fs::write(&p, body).unwrap();
        p.display().to_string()
    }
    /// The lines of the `n`th call's prompt that name a file. HT-11: a new session's message starts with the Chief's Memory
    /// block, whose lines start with "- " too, so only the lines after the files' heading count.
    fn file_lines(&self, n: usize) -> Vec<String> {
        let prompt = self.calls()[n]["prompt"].as_str().unwrap().to_string();
        let files = prompt.rsplit_once("(Files added to this message").map(|(_, rest)| rest.to_string()).unwrap_or_default();
        files.lines().filter(|l| l.starts_with("- ")).map(str::to_string).collect()
    }
}

#[tokio::test]
async fn a_docx_added_to_a_message_names_its_readable_copy_and_the_chief_reads_that_one() {
    let t = setup().await;
    let body = docx("Offer", "Two weeks of work.");
    let (thread, s) = t.send(None, "FAKE_READ_FILES What does the offer say?", vec![t.file_bytes("Offer 2026.docx", &body), t.file("notes.txt", "some notes")]).await;
    assert_eq!(s.status, "succeeded", "{s:?}");
    let msgs = chat::messages(&t.st.db, &thread).unwrap();
    assert_eq!(names(&msgs[0].files), ["Offer 2026.docx", "notes.txt"]);
    let (copy, notes) = (app_chat::lead_file_path(&t.st, &msgs[0].files[0]), app_chat::lead_file_path(&t.st, &msgs[0].files[1]));
    let md = copy.with_file_name("Offer 2026.docx.md");
    assert_eq!(t.file_lines(0), [
        format!("- Offer 2026.docx: {} (to read: {})", copy.display(), md.display()),
        format!("- notes.txt: {}", notes.display()),
    ]);
    let text = std::fs::read_to_string(&md).unwrap();
    assert!(text.starts_with("Text of Offer 2026.docx, made by Hersir for reading: layout and pictures are left out.\n"), "{text}");
    assert_eq!(text, docx_md("Offer 2026.docx", "Offer", "Two weeks of work."));
    assert_eq!(std::fs::read(&copy).unwrap(), body, "the file's own copy is the file");
    // the Chief reads the readable copy, and the text file as before
    assert_eq!(t.last_answer(&thread), format!("Read: {text} | some notes"));

    // its instructions say so, word for word, on the line about a message's files
    let argv: Vec<String> = serde_json::from_value(t.calls()[0]["argv"].clone()).unwrap();
    let sys = &argv[argv.iter().position(|a| a == "--append-system-prompt").unwrap() + 1];
    let line = sys.lines().find(|l| l.starts_with("- Files ") && l.contains(" adds to a message are named after it")).expect("the chat files line");
    // HT-46: hand_to_coordinator's files, as attach_file is the Coordinator's now
    assert!(line.contains(" A Word, Excel, PowerPoint, OpenDocument or RTF file comes with \"to read:\" and the path of a readable copy beside it, its text as Markdown: read that one; hand_to_coordinator's files still take the file's own path."),
            "{line}");
}

#[tokio::test]
async fn files_hersir_cant_read_say_why_after_their_copy_and_the_other_files_of_the_message_still_come() {
    let t = setup().await;
    let (bad, locked, renamed, good) = (damaged_xlsx(), locked_docx(), b"just text".to_vec(), docx("Fine", "Read this."));
    let sent = vec![
        t.file_bytes("broken.xlsx", &bad), t.file_bytes("locked.docx", &locked), t.file_bytes("renamed.docx", &renamed),
        t.file_bytes("shot.png", b"\x89PNG\r\n\x1a\n"), t.file_bytes("good.docx", &good), t.file("data.csv", "a,b"),
    ];
    let (thread, s) = t.send(None, "Have a look", sent).await;
    assert_eq!(s.status, "succeeded", "{s:?}");
    let files = chat::messages(&t.st.db, &thread).unwrap()[0].files.clone();
    let copies: Vec<PathBuf> = files.iter().map(|f| app_chat::lead_file_path(&t.st, f)).collect();
    let lines = t.file_lines(0);
    assert_eq!(lines.len(), 6, "{lines:?}");
    for (i, says) in [(0, "it can't be opened as an Excel workbook"), (1, "protected with a password"), (2, "it can't be opened as a Word document")] {
        let start = format!("- {}: {} (no readable copy: ", files[i].name, copies[i].display());
        assert!(lines[i].starts_with(&start) && lines[i].ends_with(')') && lines[i].contains(says), "{}", lines[i]);
        assert!(!copies[i].with_file_name(format!("{}.md", files[i].name)).exists());
    }
    assert_eq!(lines[3], format!("- shot.png: {}", copies[3].display()));
    assert_eq!(lines[4], format!("- good.docx: {} (to read: {}.md)", copies[4].display(), copies[4].display()));
    assert_eq!(lines[5], format!("- data.csv: {}", copies[5].display()));
    for (c, body) in copies.iter().zip([&bad, &locked, &renamed]) {
        assert_eq!(&std::fs::read(c).unwrap(), body, "its copy still comes: {}", c.display());
    }
    assert_eq!(std::fs::read_to_string(copies[4].with_file_name("good.docx.md")).unwrap(), docx_md("good.docx", "Fine", "Read this."));
}

#[tokio::test]
async fn attach_file_still_attaches_a_docx_by_its_own_copys_path() {
    let t = setup().await;
    let ident = tasks::get(&t.st.db, &t.task).unwrap().identifier;
    let body = docx("Contract", "Signed.");
    let (thread, s) = t.send(None, &format!("Attach this to {ident}"), vec![t.file_bytes("contract.docx", &body)]).await;
    assert_eq!(s.status, "succeeded", "{s:?}");
    // HT-46: the Chief hands it on by its own copy's path, not its readable copy's, and KADE's Coordinator attaches it
    let msg = chat::messages(&t.st.db, &thread).unwrap()[0].clone();
    let copy = app_chat::lead_file_path(&t.st, &msg.files[0]).display().to_string();
    // (the Coordinator's turn calls attach_file with the path its message names)
    std::fs::write(t.st.data_dir.join("chat/fake-tool-calls.json"), json!([["attach_file", {"path": copy, "task": ident}]]).to_string()).unwrap();
    let request = format!("Attach this to {ident}");
    let handed = tools::call_in(&t.st, &t.lead, Some(&thread), "hand_to_coordinator", json!({"project": "KADE", "request_md": request, "files": [copy]}))
        .await.unwrap();
    let on_task = t.until_files(1).await;
    assert_eq!(names(&on_task), ["contract.docx"], "{handed}");
    assert_eq!(std::fs::read(files::blob_path(&t.st.data_dir, &on_task[0].sha256)).unwrap(), body, "the document itself, not its text");
    let coordinator = gizai_core::coordinator::thread_id(&t.st.db, &tasks::get(&t.st.db, &t.task).unwrap().project_id.unwrap()).unwrap().expect("KADE's thread");
    // the file can be on the card before the Coordinator's stream shows the call's result: wait for that
    let result = |m: &chat::ChatMessage| m.role == "tool" && m.tool.as_ref().is_some_and(|c| c["isError"].is_boolean());
    let mut tool = None;
    for _ in 0..200 {
        tool = chat::messages(&t.st.db, &coordinator).unwrap().into_iter().find(result);
        if tool.is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let tool = tool.unwrap_or_else(|| panic!("its call's result: {:?}", chat::messages(&t.st.db, &coordinator).unwrap()));
    assert_eq!((tool.tool_name.as_deref(), tool.tool.as_ref().map(|c| c["isError"].clone())), (Some("mcp__hersir__attach_file"), Some(Value::Bool(false))));
}

#[tokio::test]
async fn the_chief_reads_a_docx_on_a_project_at_the_readable_path_get_project_gives() {
    let t = setup().await;
    let p = projects::list(&t.st.db).unwrap().into_iter().find(|p| p.key == "KADE").unwrap().id;
    let plan = t.file_bytes("Adviesplan.docx", &docx("Adviesplan", "het datamodel"));
    files::add_from_path(&t.st.db, &t.st.you_id, &t.st.data_dir, "project", &p, Path::new(&plan)).unwrap();
    let (thread, s) = t.send(None, "FAKE_GET_PROJECT KADE FAKE_READ_FILES What does the Adviesplan say?", vec![]).await;
    assert_eq!(s.status, "succeeded", "{s:?}");
    // (an answer is kept without its last line end)
    assert_eq!(t.last_answer(&thread), format!("Read: {}", docx_md("Adviesplan.docx", "Adviesplan", "het datamodel").trim_end()));
}

// ---- GA-311 QA: a Pages, Keynote, Numbers, .doc or .ppt file added to a message comes with its PDF copy, made by
// LibreOffice ----

use super::fake_soffice;
use gizai_agents::libreoffice::{LibreOffice, Program};

impl T {
    /// Hersir's LibreOffice runs `program` from now on (its profile as Hersir keeps it, its usual limit).
    fn libreoffice(&mut self, program: Program) {
        self.st.libreoffice = Arc::new(LibreOffice { program, ..(*self.st.libreoffice).clone() });
    }
}

#[cfg(unix)]
#[tokio::test]
async fn a_doc_and_a_ppt_in_one_message_each_name_their_pdf_copy_and_the_chiefs_instructions_say_so() {
    let mut t = setup().await;
    let fake = fake_soffice::install_fake(&t.dir.path().join("bin").join("soffice"));
    t.libreoffice(Program::At(fake));
    let sent = vec![t.file_bytes("Brief 2026.doc", b"the brief"), t.file_bytes("Deck.PPT", b"the deck"), t.file("notes.txt", "some notes")];
    let (thread, s) = t.send(None, "What do these say?", sent).await;
    assert_eq!(s.status, "succeeded", "{s:?}");
    let files = chat::messages(&t.st.db, &thread).unwrap()[0].files.clone();
    assert_eq!(names(&files), ["Brief 2026.doc", "Deck.PPT", "notes.txt"]);
    let copies: Vec<PathBuf> = files.iter().map(|f| app_chat::lead_file_path(&t.st, f)).collect();
    let pdfs = [copies[0].with_file_name("Brief 2026.doc.pdf"), copies[1].with_file_name("Deck.PPT.pdf")];
    assert_eq!(t.file_lines(0), [
        format!("- Brief 2026.doc: {} (to read: {})", copies[0].display(), pdfs[0].display()),
        format!("- Deck.PPT: {} (to read: {})", copies[1].display(), pdfs[1].display()),
        format!("- notes.txt: {}", copies[2].display()),
    ]);
    for (pdf, body) in pdfs.iter().zip(["the brief", "the deck"]) {
        let b = std::fs::read(pdf).unwrap();
        assert!(fake_soffice::whole_pdf(&b) && String::from_utf8_lossy(&b).contains(&format!("% {body}")), "{}", pdf.display());
    }
    assert_eq!(std::fs::read(&copies[0]).unwrap(), b"the brief", "the file's own copy is the file");
    assert_eq!(fake_soffice::calls(&t.st.libreoffice.profile).len(), 2);

    // its instructions say so, word for word, after GA-310's sentence on the line about a message's files
    let argv: Vec<String> = serde_json::from_value(t.calls()[0]["argv"].clone()).unwrap();
    let sys = &argv[argv.iter().position(|a| a == "--append-system-prompt").unwrap() + 1];
    let line = sys.lines().find(|l| l.starts_with("- Files ") && l.contains(" adds to a message are named after it")).expect("the chat files line");
    assert!(line.ends_with("hand_to_coordinator's files still take the file's own path. Pages, Keynote, Numbers, .doc and .ppt files get a PDF copy instead, when LibreOffice is installed."),
            "{line}");
}

#[tokio::test]
async fn without_libreoffice_a_pages_file_says_hersir_needs_it_and_its_own_copy_and_path_still_come() {
    let mut t = setup().await;
    t.libreoffice(Program::Missing);
    let sent = vec![t.file_bytes("Offerte.pages", b"pages bytes"), t.file_bytes("Old.ppt", b"ppt bytes"), t.file("data.csv", "a,b")];
    let (thread, s) = t.send(None, "Have a look", sent).await;
    assert_eq!(s.status, "succeeded", "{s:?}");
    let files = chat::messages(&t.st.db, &thread).unwrap()[0].files.clone();
    let copies: Vec<PathBuf> = files.iter().map(|f| app_chat::lead_file_path(&t.st, f)).collect();
    assert_eq!(t.file_lines(0), [
        format!("- Offerte.pages: {} (no readable copy: Hersir needs LibreOffice to read .pages files: install it from https://www.libreoffice.org, or save the file as PDF or .docx)", copies[0].display()),
        format!("- Old.ppt: {} (no readable copy: Hersir needs LibreOffice to read .ppt files: install it from https://www.libreoffice.org, or save the file as PDF or .docx)", copies[1].display()),
        format!("- data.csv: {}", copies[2].display()),
    ]);
    assert_eq!(std::fs::read(&copies[0]).unwrap(), b"pages bytes");
    assert!(!copies[0].with_file_name("Offerte.pages.pdf").exists());
}

#[cfg(unix)]
#[tokio::test]
async fn a_conversion_that_fails_says_why_on_its_line_and_the_other_files_of_the_message_still_come() {
    let mut t = setup().await;
    let fake = fake_soffice::install_fake(&t.dir.path().join("bin").join("soffice"));
    t.libreoffice(Program::At(fake));
    let good = docx("Fine", "Read this.");
    let sent = vec![t.file_bytes("broken.key", b"FAKE_FAIL"), t.file_bytes("good.docx", &good), t.file_bytes("ok.numbers", b"fine")];
    let (thread, s) = t.send(None, "Have a look", sent).await;
    assert_eq!(s.status, "succeeded", "{s:?}");
    let files = chat::messages(&t.st.db, &thread).unwrap()[0].files.clone();
    let copies: Vec<PathBuf> = files.iter().map(|f| app_chat::lead_file_path(&t.st, f)).collect();
    assert_eq!(t.file_lines(0), [
        format!("- broken.key: {} (no readable copy: LibreOffice couldn't make a PDF of it (Error: source file could not be loaded))", copies[0].display()),
        format!("- good.docx: {} (to read: {}.md)", copies[1].display(), copies[1].display()),
        format!("- ok.numbers: {} (to read: {}.pdf)", copies[2].display(), copies[2].display()),
    ]);
}

#[tokio::test]
async fn with_libreoffice_a_doc_and_a_ppt_made_with_it_in_one_message_each_get_a_pdf_of_their_pages() {
    let Some(soffice) = fake_soffice::real() else { return fake_soffice::skipped("real chat doc and ppt") };
    let (doc, ppt) = fake_soffice::old_doc_and_ppt(&soffice);
    // open_state's LibreOffice, as Hersir runs it: found on the PATH the coding CLIs get
    let t = setup().await;
    assert_eq!(t.st.libreoffice.program, Program::Find);
    let (thread, s) = t.send(None, "What do these say?", vec![t.file_bytes("Brief.doc", doc), t.file_bytes("Deck.ppt", ppt)]).await;
    assert_eq!(s.status, "succeeded", "{s:?}");
    let files = chat::messages(&t.st.db, &thread).unwrap()[0].files.clone();
    let copies: Vec<PathBuf> = files.iter().map(|f| app_chat::lead_file_path(&t.st, f)).collect();
    let pdfs = [copies[0].with_file_name("Brief.doc.pdf"), copies[1].with_file_name("Deck.ppt.pdf")];
    assert_eq!(t.file_lines(0), [
        format!("- Brief.doc: {} (to read: {})", copies[0].display(), pdfs[0].display()),
        format!("- Deck.ppt: {} (to read: {})", copies[1].display(), pdfs[1].display()),
    ]);
    for pdf in &pdfs {
        let b = std::fs::read(pdf).unwrap();
        assert!(fake_soffice::whole_pdf(&b), "{}", pdf.display());
        assert_eq!(fake_soffice::pages(&b), 2, "every page of {}", pdf.display());
    }
    assert_eq!(t.st.libreoffice.profile, t.st.data_dir.join("libreoffice"));
    #[cfg(target_os = "linux")]
    {
        let profile = t.st.libreoffice.profile.to_string_lossy().into_owned();
        assert!(fake_soffice::wait_for(std::time::Duration::from_secs(5), || fake_soffice::running_with(&profile).is_empty()), "no soffice left running");
    }
}
