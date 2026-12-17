// Linux and macOS only: these tests run shell or Python scripts as fake programs, which Windows can't start.
#![cfg(unix)]
// GA-45: an agent's folders end to end, with the fake CLIs (never the real ones). HT-49: agents have no folders of Hersir's
// own any more: folders saved before stay in the database but no run gets them (no --add-dir, no rule, no note in the run
// log), create_agent and update_agent refuse `folders`, and update_checkout (GA-44) no longer asks the Chief's list.
use std::path::{Path, PathBuf};

use gizai_core::clis::Cli;
use gizai_core::folders::Folder;
use gizai_core::model::{AgentInput, TaskPatch};
use gizai_core::team;
use serde_json::{Value, json};

const FAKE_CLAUDE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude.sh");

fn git_repo(dir: &Path) -> PathBuf {
    let repo = dir.join("repo");
    std::fs::create_dir(&repo).unwrap();
    for a in [&["init", "-q", "-b", "main"][..], &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "--allow-empty", "-m", "i"][..]] {
        assert!(std::process::Command::new("git").args(a).current_dir(&repo).status().unwrap().success());
    }
    repo
}

fn f(path: &Path, access: &str) -> Folder {
    Folder { path: path.display().to_string(), access: access.into() }
}

fn real(p: &Path) -> String {
    p.canonicalize().unwrap().display().to_string()
}

/// A read folder and a read and change folder that are there, and a read folder that isn't.
struct Dirs {
    shared: PathBuf,
    out: PathBuf,
    gone: PathBuf,
}

fn dirs(tmp: &Path) -> Dirs {
    let d = Dirs { shared: tmp.join("shared"), out: tmp.join("out"), gone: tmp.join("gone") };
    std::fs::create_dir_all(&d.shared).unwrap();
    std::fs::create_dir_all(&d.out).unwrap();
    d
}

/// Gives `test_task`'s backend agent these folders (as the agent form does), on the CLI `cli` ("" for Claude Code).
fn give_folders(st: &gizai_lib::AppState, cli: &str, list: Vec<Folder>) -> String {
    let (_, m) = team::all_agents(&st.db).unwrap().into_iter().find(|(_, m)| m.role_key == "backend").unwrap();
    team::update_agent(&st.db, &st.you_id, &m.actor_id, AgentInput { name: m.name.clone(), role_key: "backend".into(), adapter: cli.into(),
        folders: Some(list), ..Default::default() }).unwrap();
    m.actor_id
}

fn stderr_of(run: &gizai_core::model::Run) -> String {
    std::fs::read_to_string(Path::new(&run.log_path).with_extension("stderr.log")).unwrap()
}

/// The fake's `argv:` line, split at the spaces between arguments.
fn argv_line(stderr: &str) -> String {
    stderr.lines().find_map(|l| l.strip_prefix("argv: ")).unwrap_or_else(|| panic!("no argv in {stderr}")).to_string()
}

fn events(st: &gizai_lib::AppState, run_id: &str) -> Vec<Value> {
    gizai_lib::runs::events_for(st, run_id).into_iter().map(|e| serde_json::to_value(&e.event).unwrap()).collect()
}

#[tokio::test]
async fn a_claude_code_run_gets_none_of_its_saved_folders_and_the_run_log_has_no_note_about_them() {
    let tmp = real_tempdir();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    let task = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    let d = dirs(tmp.path());
    give_folders(&st, "", vec![f(&d.shared, "read"), f(&d.gone, "read"), f(&d.out, "change")]);

    let s = gizai_lib::runs::run_once(&st, &task, None, Some(FAKE_CLAUDE.into())).await.unwrap();
    assert_eq!((s.status.as_str(), s.outcome.as_deref()), ("succeeded", Some("ready_for_testing")), "the run starts and finishes");
    let run = gizai_core::runs::get(&st.db, &s.run_id).unwrap();
    // HT-49: no note about a folder, the missing one included
    let log = std::fs::read_to_string(&run.log_path).unwrap();
    assert!(!log.contains("gizai_note") && !log.contains("Skipped the folder"), "{log}");
    let evs = events(&st, &s.run_id);
    assert!(evs.iter().all(|e| e["kind"] != "note"), "{evs:?}");
    // the command line: none of the saved folders, and no rule that names them
    let argv = argv_line(&stderr_of(&run));
    for p in [real(&d.shared), real(&d.out), d.gone.display().to_string()] {
        assert!(!argv.contains(&p), "{p} isn't passed: {argv}");
    }
    assert!(!argv.contains("--disallowedTools="), "{argv}");
}

#[tokio::test]
async fn a_live_run_with_a_saved_missing_folder_starts_with_the_clis_own_events() {
    let tmp = real_tempdir();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    let task = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    let d = dirs(tmp.path());
    give_folders(&st, "", vec![f(&d.gone, "change")]);
    gizai_core::tasks::update(&st.db, &st.you_id, &task, TaskPatch { description_md: Some("FAKE_HANG".into()), ..Default::default() }).unwrap();
    let (run_id, done) = gizai_lib::runs::start(&st, &task, None, Some(FAKE_CLAUDE.into()), "manual").await.unwrap();
    let mut evs = vec![];
    for _ in 0..50 {
        evs = events(&st, &run_id);
        if !evs.is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert_eq!(evs[0]["kind"], "init", "no note first (HT-49): {evs:?}");
    let seqs: Vec<u64> = gizai_lib::runs::events_for(&st, &run_id).iter().map(|e| e.seq).collect();
    assert_eq!(seqs, (0..seqs.len() as u64).collect::<Vec<_>>(), "numbered from 0");
    gizai_lib::runs::stop(&st, &run_id);
    let _ = tokio::time::timeout(std::time::Duration::from_secs(20), done).await;
}

#[tokio::test]
async fn a_codex_run_gets_none_of_its_saved_folders_and_no_note_about_them() {
    let tmp = real_tempdir();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    let task = gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    let mut list: Vec<Cli> = gizai_core::clis::list(&st.db).unwrap();
    // HT-108: Codex's app server (its fake)
    let fake = crate::fake_codex::folder(tmp.path());
    list.push(Cli { name: "Codex".into(), kind: "codex".into(), command: crate::fake_codex::FAKE_CODEX.into(),
                    env: vec![crate::fake_codex::dir_line(&fake)], ..Default::default() });
    let codex = gizai_lib::clis::save(&st, list).unwrap().into_iter().find(|c| c.cli.name == "Codex").unwrap().cli.id;
    let d = dirs(tmp.path());
    give_folders(&st, &codex, vec![f(&d.shared, "read"), f(&d.out, "change")]);

    let s = gizai_lib::runs::run_once(&st, &task, None, None).await.unwrap();
    assert_eq!((s.status.as_str(), s.outcome.as_deref()), ("succeeded", Some("ready_for_testing")));
    let run = gizai_core::runs::get(&st.db, &s.run_id).unwrap();
    let argv = argv_line(&stderr_of(&run));
    assert_eq!(argv, "app-server");
    // nothing of them goes to Codex's app server either: not in its thread's settings, not as a writable root of its sandbox
    let call = crate::fake_codex::last(&fake);
    let sent = call["requests"].to_string();
    assert!(!sent.contains(&real(&d.out)) && !sent.contains(&real(&d.shared)), "{sent}");
    assert!(!crate::fake_codex::roots(&call).iter().any(|r| r.contains(&real(&d.out))), "{call}");
    let evs = events(&st, &s.run_id);
    assert!(evs.iter().all(|e| e["kind"] != "note"), "{evs:?}");
    assert_eq!(evs[0]["kind"], "init", "the header is read as before: {evs:?}");
}

struct Lead {
    st: gizai_lib::AppState,
    lead: String,
    _dir: tempfile::TempDir,
}

fn lead() -> Lead {
    let dir = real_tempdir();
    let st = gizai_lib::test_state(dir.path());
    // the fake answers Claude Code's model list
    gizai_core::settings::set(&st.db, "claude_bin", &FAKE_CLAUDE.to_string()).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let lead = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    Lead { st, lead, _dir: dir }
}

fn agent_named(st: &gizai_lib::AppState, name: &str) -> Option<team::Member> {
    team::all_agents(&st.db).unwrap().into_iter().map(|(_, m)| m).find(|m| m.name == name)
}

#[tokio::test]
async fn the_chiefs_create_agent_and_update_agent_refuse_folders_and_leave_saved_ones_as_they_are() {
    let t = lead();
    let shared = t._dir.path().join("shared");
    std::fs::create_dir_all(&shared).unwrap();
    let call = |name: &'static str, args: Value| gizai_lib::tools::call(&t.st, &t.lead, name, args);
    let gone = "Hersir's agents have no folders any more.";
    let e = call("create_agent", json!({"name": "Backend Agent", "role": "backend", "folders": [{"path": shared.display().to_string(), "access": "change"}]}))
        .await.unwrap_err();
    assert_eq!(e, gone);
    assert!(agent_named(&t.st, "Backend Agent").is_none(), "nothing was created");

    call("create_agent", json!({"name": "Backend Agent", "role": "backend"})).await.unwrap();
    let m = agent_named(&t.st, "Backend Agent").unwrap();
    assert!(m.folders.is_empty());
    // folders saved before HT-49
    team::update_agent(&t.st.db, &t.st.you_id, &m.actor_id, AgentInput { name: m.name.clone(), role_key: "backend".into(),
        folders: Some(vec![f(&shared, "read")]), ..Default::default() }).unwrap();
    let want = vec![f(&shared, "read")];
    for folders in [json!([{"path": shared.display().to_string(), "access": "change"}]), json!([]), json!("/")] {
        let e = call("update_agent", json!({"agent": "Backend Agent", "folders": folders})).await.unwrap_err();
        assert_eq!(e, gone);
        assert_eq!(team::agent(&t.st.db, &m.actor_id).unwrap().folders, want, "nothing changed");
    }
    // a change to its other settings leaves the saved list as it is
    call("update_agent", json!({"agent": "Backend Agent", "model": "sonnet"})).await.unwrap();
    let after = team::agent(&t.st.db, &m.actor_id).unwrap();
    assert_eq!((after.model.as_deref(), after.folders), (Some("sonnet"), want));
    // and the Chief's own
    let e = call("update_agent", json!({"agent": "Team Lead", "folders": [{"path": "/srv", "access": "change"}]})).await.unwrap_err();
    assert_eq!(e, gone);
    // the tool's description says so
    let catalog = gizai_lib::tools::catalog().into_iter().find(|d| d.name == "update_agent").unwrap().description;
    assert!(catalog.contains("Agents have no folders, monthly budget, Use memory or shared memory folder of Hersir's own any more."), "{catalog}");
}

#[test]
fn update_checkout_may_update_a_folder_whatever_the_chiefs_saved_folders_say() {
    let t = lead();
    let repos = t._dir.path().join("repos");
    let (kade, shop) = (repos.join("kade"), repos.join("shop"));
    std::fs::create_dir_all(&kade).unwrap();
    std::fs::create_dir_all(&shop).unwrap();
    assert_eq!(gizai_lib::folders::lead_may_update(&t.st, &kade), Ok(()), "no list: GA-44's own rules");
    // HT-49: a list saved before, with shop set to read, no longer refuses it
    let m = team::agent(&t.st.db, &t.lead).unwrap();
    team::update_agent(&t.st.db, &t.st.you_id, &t.lead, AgentInput { name: m.name, role_key: "lead".into(), chat_enabled: Some(true),
        folders: Some(vec![f(&kade, "change"), f(&shop, "read")]), ..Default::default() }).unwrap();
    for p in [kade.clone(), kade.join("src"), shop.join("src"), shop.clone(), t._dir.path().join("elsewhere")] {
        assert_eq!(gizai_lib::folders::lead_may_update(&t.st, &p), Ok(()), "{}", p.display());
    }
    let lead = team::agent(&t.st.db, &t.lead).unwrap();
    assert!(gizai_lib::folders::lead_folders(&t.st, &lead).is_empty(), "the Chief has no folders for --add-dir");
}

#[test]
fn the_forms_check_refuses_gizais_data_folder_and_warns_about_a_main_checkout() {
    let tmp = real_tempdir();
    let st = gizai_lib::test_state(tmp.path());
    let repo = git_repo(tmp.path());
    gizai_lib::test_task(&st, repo.to_str().unwrap(), "backend");
    let check = |folder: Folder| gizai_lib::folders::check(&st, &[folder]).remove(0);
    let checks = [check(f(&st.data_dir.join("worktrees"), "read")), check(f(&repo, "change")), check(f(&repo, "read")),
                  check(Folder { path: "~/.ssh".into(), access: "read".into() })];
    assert!(checks[0].error.as_deref().unwrap().contains("Hersir's data folder"), "{checks:?}");
    assert_eq!(checks[1].error, None);
    assert!(checks[1].warning.as_deref().unwrap().starts_with("This is Kade's main checkout"), "{checks:?}");
    assert_eq!((&checks[2].error, &checks[2].warning), (&None, &None), "reading it is fine: {checks:?}");
    assert!(checks[3].error.as_deref().unwrap().contains("keys or logins"), "{checks:?}");
}

/// A temp folder by its real path, the way git and Gizai report it: on macOS /var/folders is /private/var/folders, and on
/// Windows TEMP can be a short name (RUNNER~1) that git gives in full. Without the \\?\ that canonicalize puts before a
/// Windows drive.
fn real_tempdir() -> tempfile::TempDir {
    let base = std::env::temp_dir().canonicalize().unwrap();
    let base = std::path::PathBuf::from(base.to_string_lossy().trim_start_matches(r"\\?\").to_string());
    tempfile::tempdir_in(base).unwrap()
}
