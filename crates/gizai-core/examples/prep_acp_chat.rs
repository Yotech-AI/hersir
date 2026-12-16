//! HT-106 QA: prepares a copy of the demo data for the UI test of the chat on an Other CLI that speaks ACP: the fake
//! (crates/gizai-agents/tests/fake-acp.cjs, run by node as `node '<fake>' acp`) saved as "my-agent", of kind `acp`, with its
//! sessions in a scratch folder of its own; an Other that reads plain text, "aider" (`sh`, so its program is found); and a Chief
//! with Chat on whose line in Settings → Defaults is my-agent with its own model and effort. Claude Code points at the fake
//! Claude, so nothing real starts.
//! usage: cargo run -p gizai-core --example prep_acp_chat -- <data dir> <fake claude> <node> <fake-acp.cjs>
use gizai_core::{clis, db::Db, model::*, runs_on, seed::ensure_seed, settings, team};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (dir, fake, node, acp) = (&a[1], &a[2], &a[3], &a[4]);
    let db = Db::open(&std::path::Path::new(dir).join("gizai.db")).unwrap();
    let s = ensure_seed(&db, "Jeffrey").unwrap();
    settings::set(&db, "claude_bin", fake).unwrap();
    let sessions = std::path::Path::new(dir).join("fake-acp");
    std::fs::create_dir_all(&sessions).unwrap();
    let saved = clis::save(&db, vec![
        clis::Cli { name: "my-agent".into(), kind: "acp".into(), command: node.clone(), args: format!("'{acp}' acp"),
                    env: vec![format!("FAKE_ACP_DIR={}", sessions.display())], ..Default::default() },
        clis::Cli { name: "aider".into(), kind: "other".into(), command: "sh".into(), args: "-c true".into(), ..Default::default() },
    ]).unwrap();
    let mine = saved.iter().find(|c| c.kind == "acp").expect("my-agent saved").id.clone();
    team::add_agent(&db, &s.you_id, &s.team_id,
        AgentInput { name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    runs_on::set_chief(&db, &s.you_id, runs_on::RunsOn { cli: mine, model: None, effort: None }).unwrap();
}
