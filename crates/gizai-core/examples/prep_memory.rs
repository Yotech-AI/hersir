//! Prepares a copy of the demo data for the UI Memory test (GA-68): a paused Backend Agent, Chief and Backend Agent 2 (agents
//! paused in Settings too, Claude Code pointed at the fake), and notes that link each other. HT-90: Memory is the Chief's,
//! so they are in `Chief/`: Chief/Use SQLite links Chief/Deploy steps (also its #Rollback heading), a note that doesn't exist
//! yet (Backup plan), embeds Chief/Release checklist and names the card KADE-1; Chief/Flaky tests names Deploy steps without
//! a link (an unlinked mention). The Chief learned a line in a run on KADE-1, which goes in Chief/Notes (Recently changed:
//! an agent, in a run). Two notes from before HT-90, Lessons/Old lesson and the Backend Agent's Agents/Backend Agent/Notes,
//! are in Chief/Archive/, read only, as Hersir's move at start puts them.
//! Prints the id of Chief/Use SQLite, then the Backend Agent's id, on one line.
//! usage: cargo run -p gizai-core --example prep_memory -- <data dir> <fake claude>
use gizai_core::memory::{self, Who};
use gizai_core::{db::Db, ids, model::*, runs, seed::ensure_seed, settings, tasks, team};

#[path = "common/old_notes.rs"]
mod old_notes;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (dir, fake) = (&a[1], &a[2]);
    let db = Db::open(&std::path::Path::new(dir).join("gizai.db")).unwrap();
    let s = ensure_seed(&db, "Jeffrey").unwrap();
    settings::set(&db, "claude_bin", fake).unwrap();
    settings::set(&db, "agents_paused", &true).unwrap();
    let agent = |name: &str, role: &str, chat: Option<bool>| {
        let id = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: name.into(), role_key: role.into(), chat_enabled: chat, ..Default::default() }).unwrap();
        team::set_agent_status(&db, &s.you_id, &id, "paused").unwrap();
        id
    };
    // the Backend Agent first: Memory still puts the Chief first
    let backend = agent("Backend Agent", "backend", None);
    let lead = agent("Chief", "lead", Some(true));
    agent("Backend Agent 2", "backend", None);
    memory::ensure_lead_notes(&db, &lead, "Jeffrey").unwrap();

    let you = Who::Person(s.you_id.clone());
    // from before HT-90: a shared note and an agent's, moved to Chief/Archive/ below
    old_notes::old_note(&db, &you, "Lessons/Old lesson", "---\ntype: lesson\n---\n# Old lesson\n\nKept from before: see [[Use SQLite]].\n");
    old_notes::old_note(&db, &you, "Agents/Backend Agent/Notes", "# Notes\n\n## Learned\n\n- 2026-10-09 (KADE-1): The fake CLI prints its events.\n");

    let note = |path: &str, body: &str| memory::write(&db, &you, path, body, None, None).unwrap().id;
    let sqlite = note("Chief/Use SQLite", "---\ntype: decision\ntags: [storage]\n---\n# Use SQLite\n\n\
Data stays on this computer. Deploy with [[Deploy steps]]; [[Deploy steps#Rollback|roll back]] when it breaks. Not written \
yet: [[Backup plan]].\n\n![[Release checklist]]\n\nFirst seen on KADE-1.\n");
    note("Chief/Deploy steps", "---\ntype: workflow\ntags: [ops]\n---\n# Deploy steps\n\n## Build\n\nRun the release build \
PREVIEW-MARK.\n\n## Rollback\n\nInstall the release before.\n");
    note("Chief/Release checklist", "Read the changelog before a release EMBED-MARK.\n");
    note("Chief/Flaky tests", "The Deploy steps note says how to deploy; tests wait for the lock.\n");
    old_notes::archive(&db, &s.you_id);

    let all = tasks::list(&db, &TaskFilter::default()).unwrap();
    let kade1 = all.iter().find(|t| t.identifier == "KADE-1").unwrap().id.clone();
    let run = runs::create(&db, &lead, &kade1, "lead", &ids::new_id(), "/tmp", "/tmp", "b", "/tmp/l").unwrap();
    runs::finish(&db, &run, "succeeded", None, 0, 0, 0, None).unwrap();
    memory::append(&db, &Who::Lead(lead.clone()), &memory::lead_notes_path(), Some("Learned"), "- 2026-10-10 (KADE-1): Run the fake CLI in tests.",
                   Some(&run)).unwrap();
    println!("{sqlite} {backend}");
}
