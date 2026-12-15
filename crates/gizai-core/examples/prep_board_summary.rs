//! Prepares a copy of the demo data for the UI test of the summary of the boards (HT-73): a Chief with Chat on, Claude Code
//! pointed at the fake and watching the boards off, so no beat of the heartbeat and no board check runs at the start. The main
//! chat has been quiet for 40 minutes: your message and the Chief's answer, then the summary Hersir posts there by itself, built
//! from the boards as a beat builds it (`board_summary::projects`, its text and meta). Since your message KADE-3 went on hold,
//! KADE-5 (new) reached Review, KADE-6 (new) Deploy, KADE-7 and KADE-8 (new) Done, and GFW-4 Done again. Kade portal's block has
//! 7 rows (Show all 7): KADE-1 and KADE-2 run (Backend Agent, QA Agent), KADE-5 waits for your review, KADE-3 is on hold, and
//! KADE-6, KADE-7 and KADE-8 finished. Groene Fiets webshop's has 3: GFW-1 runs (Backend Agent), GFW-2 waits for you, GFW-4
//! finished. Prints the main chat's id.
//! usage: cargo run -p gizai-core --example prep_board_summary -- <data dir> <fake claude>
use gizai_core::board_summary::{self, Live, Summary};
use gizai_core::{chat, db::Db, ids, model::*, seed::ensure_seed, settings, tasks, team};

/// How long the main chat has been quiet.
const QUIET: i64 = 40 * 60_000;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (dir, fake) = (std::path::Path::new(&a[1]), &a[2]);
    let db = Db::open(&dir.join("gizai.db")).unwrap();
    let s = ensure_seed(&db, "Jeffrey").unwrap();
    let you = s.you_id.clone();
    settings::set(&db, "claude_bin", fake).unwrap();
    settings::set(&db, "watch_boards", &false).unwrap();
    let chief = team::add_agent(&db, &you, &s.team_id,
        AgentInput { name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();

    // the main chat, quiet for 40 minutes: your message and the Chief's answer
    let (main, _) = chat::main_thread(&db, &you, &chief).unwrap();
    let say = |role: &str, author: &str, body: &str| {
        chat::add_message(&db, chat::NewMessage { thread_id: main.clone(), role: role.into(), author_id: Some(author.into()),
                                                  body_md: Some(body.into()), ..Default::default() }).unwrap();
    };
    say("user", &you, "Keep an eye on the boards while I'm out, please.");
    say("agent", &chief, "I will. KADE-1 and GFW-1 are in progress, and GFW-2 is in Review.");
    db.write(None, |w| {
        w.conn().execute("UPDATE chat_messages SET created_at = created_at - ?2 WHERE thread_id = ?1", rusqlite::params![main, QUIET])?;
        w.conn().execute("UPDATE chat_threads SET created_at = created_at - ?2, updated_at = updated_at - ?2 WHERE id = ?1",
                         rusqlite::params![main, QUIET])?;
        Ok(())
    }).unwrap();
    let quiet = board_summary::quiet(&db, &main).unwrap();
    let since = board_summary::since(&db, &quiet, ids::now_ms()).unwrap().expect("a chat quiet for 40 minutes");

    // what moved on the boards since then
    let cols = team::get(&db, &s.team_id).unwrap().states;
    let col = |n: &str| cols.iter().find(|x| x.name == n).unwrap().id.clone();
    let kade = gizai_core::projects::list(&db).unwrap().into_iter().find(|p| p.key == "KADE").expect("the demo's KADE").id;
    for (title, column) in [("Invoice PDF: the client's logo and address", "Review"), ("Shipments list: filter by driver", "Deploy"),
                            ("Sign in with the office's Microsoft accounts", "Done"), ("Tracking page in Dutch and English", "Done")] {
        let id = tasks::create(&db, &you, TaskInput { project_id: kade.clone(), title: title.into(), ..Default::default() }).unwrap();
        tasks::move_to(&db, &you, &id, &col(column), "").unwrap();
    }
    let k3 = tasks::id_of(&db, "KADE-3").unwrap();
    tasks::update(&db, &you, &k3, TaskPatch { hold: Some("needs_decision".into()),
                                              hold_reason: Some("Which columns does a user's own order keep?".into()), ..Default::default() }).unwrap();
    let g4 = tasks::id_of(&db, "GFW-4").unwrap();
    tasks::move_to(&db, &you, &g4, &col("Deploy"), "").unwrap();
    tasks::move_to(&db, &you, &g4, &col("Done"), "").unwrap();

    // the summary a beat posts now: the runs working and what waits for you, as the app reads them
    let live = |ident: &str, agent: &str| Live { task_id: tasks::id_of(&db, ident).unwrap(), agent: agent.into() };
    let running = [live("KADE-1", "Backend Agent"), live("KADE-2", "QA Agent"), live("GFW-1", "Backend Agent")];
    let waiting = ["KADE-5".to_string(), "GFW-2".to_string()];
    let summary = Summary { since, projects: board_summary::projects(&db, &running, &waiting, since).unwrap() };
    assert!(summary.enough() && board_summary::changed_since(&db, since).unwrap(), "the summary has rows and something changed");
    chat::add_message(&db, chat::NewMessage { thread_id: main.clone(), role: "agent".into(), author_id: Some(chief.clone()),
                                              body_md: Some(summary.text()), meta: Some(summary.meta()), ..Default::default() }).unwrap();
    println!("{main}");
}
