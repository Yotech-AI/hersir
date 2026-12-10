//! A Hersir for tests: its data in a folder of the test's own, never your keychain, Hersir Cloud or Claude Desktop.
use std::sync::Arc;

#[cfg(windows)]
use crate::mcp;
use crate::{AppState, cloud, data::open_data};

/// Gizai for a test, on the data in `dir/data`. Its first start adds no agents: a new install's five would take the
/// test's cards, and would start the real Claude Code when the test hasn't set a fake one. Tests add the agents they
/// need; `open_state` starts like a new install.
#[doc(hidden)]
pub fn test_state(dir: &std::path::Path) -> AppState {
    let mut st = open_data(dir.join("data"), Arc::new(|_| {}), false, None).expect("test state");
    // Tests keep their runs' temp folders in their own folder too, never in /var/tmp.
    st.temp_base = dir.join("run-temp");
    // Tests keep their socket in their own folder, never in the real runtime dir.
    #[cfg(unix)]
    {
        st.mcp_socket = st.data_dir.join("mcp.sock");
    }
    // Windows: a named pipe, not a file; its name is per data folder already, so a test's is its own.
    #[cfg(windows)]
    {
        st.mcp_socket = mcp::socket_path(&st.data_dir);
    }
    // GA-338: never the real Claude Desktop's settings in tests: a folder of the test's own, not made yet (as if Claude
    // Desktop isn't installed); a test that wants it installed makes the folder.
    st.claude_desktop_dir = Some(dir.join("claude-desktop"));
    // Never the real keychain in tests: one in memory, unless the test names a file for it (a debug build only: a test
    // built with --release gets the one in memory, as `secrets::from_env` would give it the system's).
    if gizai_agents::secrets::fake_file().is_none() {
        st.keychain = Arc::new(gizai_agents::secrets::MemoryKeychain::default());
        st.tokens = Arc::new(gizai_agents::oauth::TokenStore::new(st.keychain.clone()));
        // GA-404: the terminal key too (`open_data` gave it the system's keychain, under the service Hersir)
        st.terminal_keychain = st.keychain.clone();
    }
    // Never the real Hersir Cloud in tests (GA-359): an address on this computer where nothing answers, until a test points
    // it at the fake one (`cloud::Cloud::set_config`).
    st.cloud.set_config(cloud::Config { server: "http://127.0.0.1:9".into(), client_id: cloud::CLIENT_ID.into(), entitlement_key: None });
    // Never the system's keep-awake in tests (GA-325): it is only remembered (`remote::Remote::awake_held`). The doorbell
    // starts only when a test starts it (`remote::start`).
    st.remote.hold_for_tests();
    // No LibreOffice in tests, wherever it is installed (GA-311): a test that wants it sets `program` (Find for the real
    // one, At for a fake), and may set a shorter `limit`.
    st.libreoffice = Arc::new(gizai_agents::libreoffice::LibreOffice {
        program: gizai_agents::libreoffice::Program::Missing, ..(*st.libreoffice).clone()
    });
    st
}

/// A task in To do, labelled `label` and assigned to a "<Label> Agent" (role `label`; a new agent lands on its role's
/// usual columns), in project KADE (repo `repo`). Labels don't route: the assignment makes that agent start it. Reuses
/// the project and the agent on later calls.
#[doc(hidden)]
pub fn test_task(st: &AppState, repo: &str, label: &str) -> String {
    use gizai_core::model::*;
    let db = &st.db;
    let project = match gizai_core::projects::list(db).unwrap().into_iter().find(|p| p.key == "KADE") {
        Some(p) => p.id,
        None => gizai_core::projects::create(db, &st.you_id, ProjectInput { name: "Kade".into(), key: "KADE".into(),
            repo_path: Some(repo.to_string()).filter(|r| !r.is_empty()), ..Default::default() }).unwrap(),
    };
    let team_id = gizai_core::team::list(db).unwrap()[0].id.clone();
    let team = gizai_core::team::get(db, &team_id).unwrap();
    let agent = match team.members.iter().find(|m| m.kind == "agent" && m.role_key == label) {
        Some(m) => m.actor_id.clone(),
        None => {
            let name = format!("{}{} Agent", label[..1].to_uppercase(), &label[1..]);
            gizai_core::team::add_agent(db, &st.you_id, &team_id, AgentInput { name, role_key: label.into(), ..Default::default() }).unwrap()
        }
    };
    let todo = team.states.iter().find(|s| s.category == "ready").unwrap().id.clone();
    let lbl = team.labels.iter().find(|l| l.name == label).unwrap().id.clone();
    let t = gizai_core::tasks::create(db, &st.you_id, TaskInput { project_id: project, title: "Export invoices as CSV".into(), state_id: Some(todo),
        label_ids: vec![lbl], assignee_id: Some(agent), ..Default::default() }).unwrap();
    t
}
