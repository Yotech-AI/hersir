//! HT-154 QA: the computer's side of N1, a switch per kind of push for each phone (`remote::push::Kinds`,
//! `remote_push_kinds`), against GA-358's fake Hersir Cloud. "PC" is the host, signed in with *Use from other devices*
//! on; its phones are web devices (the PWA) that no Hersir plays, on the account (HT-176: nothing pairs them) and subscribed at Hersir Cloud and in PC's
//! `remote_devices`, as GA-399's tests make them.
//!
//! - `remote_push_kinds {}` → `{ on, kinds }` reads the calling device's switches (on, on, on, off until it sets them);
//!   `{ kinds: {…} }` sets only the ones it names, for the calling device only, in the settings table under
//!   `remote_push_kinds:<device id>` (no column); a session command, on neither of the window's lists. Unknown names and
//!   values that aren't booleans change nothing; a removed or unknown device is refused.
//! - A failed run pushes `runFailed` only to a phone whose "A run failed" is on; another phone's switches are untouched.
//!   Turn off notifications (`remote_push_set { on: false }`) still stops every push, whatever the switches say.
//! - The Chief's pushes follow `chief`; a card that lands in Review follows `review`.
//! - A whole run with the fake Claude Code: a question before a tool runs pushes `agentAsks` (a tap opens it under
//!   Waiting for you), and a run that crashes ends failed and pushes `runFailed` (`runs::finish_run`).
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use gizai_cloud_client::api::{Api, NewDevice};
use gizai_cloud_client::fake::{self, FakeCloud};
use gizai_cloud_client::keys::DeviceKeys;
use gizai_cloud_client::push::{self, Push};
use gizai_core::model::*;
use gizai_core::{projects, tasks, team};
use gizai_lib::cloud::{self, Config};
use gizai_lib::notifications;
use gizai_lib::remote::push::{KINDS_ARGS, KINDS_KEY, Kinds};
use gizai_lib::remote::{self, Caller, RemoteChange, dispatch};
use gizai_lib::AppState;
use serde_json::{Value, json};

use crate::main_chat;

const REMOVED: &str = "This device was removed from PC.";

struct Pc {
    st: AppState,
    id: String,
    lead: String,
    dir: tempfile::TempDir,
}

impl Drop for Pc {
    fn drop(&mut self) {
        remote::stop(&self.st);
    }
}

struct Phone {
    id: String,
    secret: [u8; 32],
}

fn browser(url: &str) -> Result<(), String> {
    let url = url.to_string();
    std::thread::spawn(move || {
        let _ = fake::browse(&url);
    });
    Ok(())
}

fn until<T>(what: &str, secs: u64, mut ok: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(secs);
    loop {
        if let Some(t) = ok() {
            return t;
        }
        assert!(Instant::now() < end, "timed out after {secs} s: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// "PC" on new data, signed in to the fake with *Use from other devices* on, its desktop notifications kept quiet, and
/// the Chief.
fn pc(f: &FakeCloud) -> Pc {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    st.cloud.set_config(Config { server: f.url().to_string(), client_id: cloud::CLIENT_ID.into(), entitlement_key: Some(f.entitlement_key()) });
    st.desktop = notifications::Desktop { show: Arc::new(|_| {}), away: Arc::new(|| true) };
    st.db.write(None, |w| {
        w.conn().execute("UPDATE devices SET name = 'PC' WHERE is_self = 1", [])?;
        Ok(())
    }).unwrap();
    assert!(cloud::sign_in(&st, browser, Duration::from_secs(60)).expect("signed in").signed_in);
    let id = st.db.device_id().to_ascii_lowercase();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let lead = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    remote::set(&st, RemoteChange { on: Some(true), keep_awake: None }).unwrap();
    assert!(remote::is_on(&st));
    Pc { st, id, lead, dir }
}

/// A web device of PC's account (HT-176: nothing pairs them) with box key `[seed; 32]`, subscribed at Hersir Cloud, push off.
fn phone(f: &FakeCloud, pc: &Pc, name: &str, seed: u8) -> Phone {
    let secret = [seed; 32];
    let id = format!("0198f00d-0000-7000-8000-0000000000{seed:02x}");
    let keys = DeviceKeys::from_secrets(&[seed.wrapping_add(1); 32], &secret);
    Api::register(f.url(), &f.browser_token(&f.account().id), &NewDevice {
        device_id: id.clone(), name: name.into(), platform: "ios".into(), app_version: env!("CARGO_PKG_VERSION").into(),
        sign_pub: keys.sign_pub_b64(), box_pub: keys.box_pub_b64(), kind: "web".into(),
    }).expect("the phone registers");
    f.set_push_subscription(&id, true);
    let (box_pub, sign_pub) = (keys.box_pub().to_vec(), STANDARD.decode(keys.sign_pub_b64()).unwrap());
    let (row_id, row_name) = (id.clone(), name.to_string());
    pc.st.db.write(None, move |w| {
        w.conn().execute("INSERT INTO remote_devices(device_id, name, kind, box_pub, sign_pub, scope, push_on, paired_at)
                          VALUES (?1, ?2, 'web', ?3, ?4, 'board', 0, 1)", rusqlite::params![row_id, row_name, box_pub, sign_pub])?;
        Ok(())
    }).unwrap();
    Phone { id, secret }
}

/// A session command as `device` calls it, with `scope`.
fn session(pc: &Pc, device: &str, scope: &str, cmd: &str, args: Value) -> Result<Value, (String, String)> {
    let runner: dispatch::Runner = Arc::new(|_: &AppState, cmd: &str, _: Value| Err(format!("{cmd} isn't the session's")));
    let handler = dispatch::handler(runner);
    handler(&pc.st, &Caller { device_id: device.to_string(), name: "Jef's iPhone".into(), scope: scope.into() }, cmd, &args)
}

fn kinds_call(pc: &Pc, device: &str, args: Value) -> Result<Value, (String, String)> {
    session(pc, device, "board", "remote_push_kinds", args)
}

fn push_on(pc: &Pc, device: &str, on: bool) {
    assert_eq!(session(pc, device, "board", "remote_push_set", json!({ "on": on })), Ok(json!({ "on": on })));
}

fn answer(on: bool, chief: bool, agent_asks: bool, review: bool, run_failed: bool) -> Value {
    json!({ "on": on, "kinds": { "chief": chief, "agentAsks": agent_asks, "review": review, "runFailed": run_failed } })
}

fn host_box_pub(f: &FakeCloud, pc: &Pc) -> [u8; 32] {
    let d = f.devices(&f.account().id).into_iter().find(|d| d.id.eq_ignore_ascii_case(&pc.id)).expect("PC on Hersir Cloud");
    STANDARD.decode(d.box_pub).unwrap().try_into().expect("32 bytes")
}

/// The pushes Hersir Cloud took for `phone` so far, opened with the phone's side of the push key.
fn opened(f: &FakeCloud, pc: &Pc, phone: &Phone) -> Vec<Push> {
    let key = push::key(&phone.secret, &host_box_pub(f, pc), &pc.id, &phone.id).expect("the phone's push key");
    f.pushes().into_iter().filter(|p| p.to == phone.id).map(|p| push::open(&key, &p.body).expect("it opens")).collect()
}

/// Waits until `phone` has `n` pushes, then a moment more to see that no other comes.
fn pushes_to(f: &FakeCloud, pc: &Pc, phone: &Phone, n: usize) -> Vec<Push> {
    until(&format!("{n} pushes to {}", phone.id), 15, || (f.pushes().iter().filter(|p| p.to == phone.id).count() >= n).then_some(()));
    std::thread::sleep(Duration::from_millis(400));
    let got = opened(f, pc, phone);
    assert_eq!(got.len(), n, "{got:#?}");
    got
}

impl Pc {
    fn project(&self) -> String {
        match projects::list(&self.st.db).unwrap().into_iter().find(|p| p.key == "KADE") {
            Some(p) => p.id,
            None => projects::create(&self.st.db, &self.st.you_id, ProjectInput { name: "Kade portal".into(), key: "KADE".into(), ..Default::default() }).unwrap(),
        }
    }
    fn card(&self, title: &str) -> String {
        tasks::create(&self.st.db, &self.st.you_id, TaskInput { project_id: self.project(), title: title.into(), ..Default::default() }).unwrap()
    }
    fn ident(&self, id: &str) -> String {
        tasks::get(&self.st.db, id).unwrap().identifier
    }
    fn move_to(&self, id: &str, category: &str) {
        let team = team::get(&self.st.db, &team::list(&self.st.db).unwrap()[0].id).unwrap();
        let col = team.states.iter().find(|s| s.category == category).unwrap().id.clone();
        tasks::move_to(&self.st.db, &self.st.you_id, id, &col, "").unwrap();
    }
}

// ---- remote_push_kinds ----

#[test]
fn remote_push_kinds_reads_and_sets_the_calling_devices_switches_only_and_keeps_them_in_settings() {
    let f = FakeCloud::start().unwrap();
    let pc = pc(&f);
    let a = phone(&f, &pc, "Jef's iPhone", 0xa1);
    let b = phone(&f, &pc, "Jef's iPad", 0xb2);
    // a session command every device may call, not one of the window's
    assert!(dispatch::SESSION.contains(&"remote_push_kinds"));
    assert!(!dispatch::ALLOWED.contains(&"remote_push_kinds") && !dispatch::HOST_ONLY.contains(&"remote_push_kinds"));

    // the defaults, on, on, on, off, with the master switch as it is (off until remote_push_set), from any scope
    for scope in ["full", "board", ""] {
        assert_eq!(session(&pc, &a.id, scope, "remote_push_kinds", json!({})), Ok(answer(false, true, true, true, false)), "{scope}");
    }
    assert_eq!(kinds_call(&pc, &a.id, json!({ "kinds": {} })), Ok(answer(false, true, true, true, false)), "an empty set only reads");
    assert_eq!(kinds_call(&pc, &a.id, json!({ "kinds": null })), Ok(answer(false, true, true, true, false)));
    assert_eq!(gizai_core::settings::get::<Value>(&pc.st.db, &format!("{KINDS_KEY}{}", a.id)).unwrap(), None, "a read stores nothing");
    push_on(&pc, &a.id, true);
    assert_eq!(kinds_call(&pc, &a.id, json!({})), Ok(answer(true, true, true, true, false)), "on is push_on");

    // it sets only the switches it names, for the calling device only
    assert_eq!(kinds_call(&pc, &a.id, json!({ "kinds": { "runFailed": true } })), Ok(answer(true, true, true, true, true)));
    assert_eq!(kinds_call(&pc, &a.id, json!({ "kinds": { "chief": false, "review": false } })), Ok(answer(true, false, true, false, true)));
    assert_eq!(kinds_call(&pc, &b.id, json!({})), Ok(answer(false, true, true, true, false)), "the other phone's are untouched");
    assert_eq!(remote::push::kinds(&pc.st, &b.id), Kinds::default());
    assert_eq!(remote::push::kinds(&pc.st, &a.id), Kinds { chief: false, agent_asks: true, review: false, run_failed: true });
    // the same device with its id in capitals
    assert_eq!(kinds_call(&pc, &a.id.to_ascii_uppercase(), json!({ "kinds": { "agentAsks": false } })), Ok(answer(true, false, false, false, true)));
    assert_eq!(kinds_call(&pc, &a.id, json!({})), Ok(answer(true, false, false, false, true)));

    // kept in the settings table under remote_push_kinds:<device id>, this computer's own (no column, no migration)
    let kept: Value = gizai_core::settings::get(&pc.st.db, &format!("remote_push_kinds:{}", a.id)).unwrap().expect("a's switches are kept");
    assert_eq!(kept, json!({ "chief": false, "agentAsks": false, "review": false, "runFailed": true }));
    assert!(gizai_core::scope::THIS_COMPUTER_PREFIXES.contains(&KINDS_KEY));
    assert!(gizai_core::scope::this_computer(&format!("remote_push_kinds:{}", a.id)), "a restore keeps it and sync never sends it");
    // the master switch is a switch of its own: turning it off keeps the switches per kind
    push_on(&pc, &a.id, false);
    assert_eq!(kinds_call(&pc, &a.id, json!({})), Ok(answer(false, false, false, false, true)));

    // what it can't take: refused with its sentence, and nothing changes (also not the names it does know)
    for bad in [
        json!({ "kinds": { "loud": true } }),
        json!({ "kinds": { "chief": true, "loud": true } }),
        json!({ "kinds": { "chief": "true" } }),
        json!({ "kinds": { "runFailed": 1 } }),
        json!({ "kinds": { "review": null } }),
        json!({ "kinds": ["chief"] }),
        json!({ "kinds": true }),
    ] {
        assert_eq!(kinds_call(&pc, &a.id, bad.clone()), Err((KINDS_ARGS.to_string(), "failed".to_string())), "{bad}");
    }
    assert_eq!(kinds_call(&pc, &a.id, json!({})), Ok(answer(false, false, false, false, true)));

    // a device that isn't the account's, or was removed: refused, and its switches don't change
    let stranger = "0198f00d-0000-7000-8000-0000000000ff";
    assert_eq!(kinds_call(&pc, stranger, json!({ "kinds": { "runFailed": true } })), Err((REMOVED.to_string(), "refused".to_string())));
    assert_eq!(gizai_core::settings::get::<Value>(&pc.st.db, &format!("{KINDS_KEY}{stranger}")).unwrap(), None);
    let gone = b.id.clone();
    pc.st.db.write(None, move |w| {
        w.conn().execute("UPDATE remote_devices SET removed_at = 5 WHERE device_id = ?1", [&gone])?;
        Ok(())
    }).unwrap();
    assert_eq!(kinds_call(&pc, &b.id, json!({})), Err((REMOVED.to_string(), "refused".to_string())));
    assert_eq!(kinds_call(&pc, &b.id, json!({ "kinds": { "chief": false } })), Err((REMOVED.to_string(), "refused".to_string())));
    assert_eq!(remote::push::kinds(&pc.st, &b.id), Kinds::default());
}

// ---- what each switch sends ----

#[test]
fn a_failed_run_pushes_only_to_a_phone_whose_a_run_failed_is_on_and_turn_off_notifications_still_stops_it() {
    let f = FakeCloud::start().unwrap();
    let pc = pc(&f);
    let a = phone(&f, &pc, "Jef's iPhone", 0xa1);
    let b = phone(&f, &pc, "Jef's iPad", 0xb2);
    push_on(&pc, &a.id, true);
    push_on(&pc, &b.id, true);
    assert!(notifications::look(&pc.st).is_empty(), "the first look takes in what is there");
    let card = pc.card("Export invoices");
    let backend = "Backend Agent";

    // by default "A run failed" is off: no push to anyone
    assert!(notifications::run_failed(&pc.st, &card, backend, Some("tests failed")).is_empty());
    std::thread::sleep(Duration::from_millis(400));
    assert!(f.pushes().is_empty(), "{:?}", f.pushes().len());

    // a turns it on: only a gets it, with the card, the agent and why; b's switches are untouched
    kinds_call(&pc, &a.id, json!({ "kinds": { "runFailed": true } })).unwrap();
    let why = format!("cargo test failed: {}", "error ".repeat(60));
    assert_eq!(notifications::run_failed(&pc.st, &card, backend, Some(&why)), [a.id.clone()]);
    let got = pushes_to(&f, &pc, &a, 1);
    assert_eq!((got[0].kind.as_str(), got[0].title.as_str(), got[0].url.as_str(), got[0].host.as_str()),
               ("runFailed", format!("PC: {}: Backend Agent's run failed", pc.ident(&card)).as_str(), format!("#/task/{card}").as_str(), pc.id.as_str()));
    assert!(got[0].body.starts_with("cargo test failed: error") && got[0].body.chars().count() <= 161, "cut: {:?}", got[0].body);
    assert!(opened(&f, &pc, &b).is_empty(), "b has A run failed off");
    assert_eq!(remote::push::kinds(&pc.st, &b.id), Kinds::default());

    // Turn off notifications on a: nothing more, though its switch is on
    push_on(&pc, &a.id, false);
    let other = pc.card("Import invoices");
    assert!(notifications::run_failed(&pc.st, &other, backend, None).is_empty());
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(f.pushes().len(), 1, "still the one push");
    // and nothing for any kind while it is off: the Chief asks, with chief on
    assert!(remote::push::kinds(&pc.st, &a.id).chief);
    main_chat::asks(&pc.st, &pc.lead, "Which API?", "question", &[], "Old or new?");
    notifications::look(&pc.st);
    // b has push on and chief on: it hears the Chief, a doesn't
    pushes_to(&f, &pc, &b, 1);
    assert_eq!(opened(&f, &pc, &a).len(), 1);
}

#[test]
fn the_chiefs_pushes_follow_the_chief_switch_and_a_card_in_review_follows_review_per_phone() {
    let f = FakeCloud::start().unwrap();
    let pc = pc(&f);
    let a = phone(&f, &pc, "Jef's iPhone", 0xa1);
    let b = phone(&f, &pc, "Jef's iPad", 0xb2);
    push_on(&pc, &a.id, true);
    push_on(&pc, &b.id, true);
    kinds_call(&pc, &a.id, json!({ "kinds": { "chief": false } })).unwrap();
    kinds_call(&pc, &b.id, json!({ "kinds": { "review": false } })).unwrap();
    assert!(notifications::look(&pc.st).is_empty(), "the first look takes in what is there");

    // the Chief asks: only b (a has The Chief asks something off)
    let question = main_chat::asks(&pc.st, &pc.lead, "Which API for the login?", "question", &[], "Old or new?");
    notifications::look(&pc.st);
    let got = pushes_to(&f, &pc, &b, 1);
    assert_eq!((got[0].kind.as_str(), got[0].url.clone()), ("leadAsks", format!("#/chat?item={question}")));
    assert!(opened(&f, &pc, &a).is_empty());

    // a card lands in Review: only a (b has A card is ready for review off); a tap opens the card
    let card = pc.card("Release notes");
    pc.move_to(&card, "review");
    notifications::look(&pc.st);
    let got = pushes_to(&f, &pc, &a, 1);
    assert_eq!(got[0], Push {
        kind: "review".into(),
        title: format!("PC: {} waits for your review", pc.ident(&card)),
        body: "Release notes".into(),
        url: format!("#/task/{card}"),
        host: pc.id.clone(),
    });
    assert_eq!(opened(&f, &pc, &b).len(), 1, "b still has only the Chief's");
}

// ---- a whole run, with the fake Claude Code ----

#[cfg(unix)]
mod whole_run {
    use super::*;
    use gizai_core::clis::Cli;
    use std::process::Command;

    const FAKE_CLAUDE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude.sh");

    fn git(dir: &Path, args: &[&str]) {
        let out = Command::new("git").args(args).current_dir(dir).output().unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    }

    fn git_repo(dir: &Path) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        git(dir, &["init", "-q", "-b", "main"]);
        git(dir, &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "--allow-empty", "-m", "i"]);
        dir.to_path_buf()
    }

    /// A card for the backend agent, on the fake Claude Code with a user settings folder of the test's own.
    fn card_on_fake(pc: &Pc, text: &str) -> (String, String) {
        let repo = git_repo(&pc.dir.path().join("site"));
        let user = pc.dir.path().join("claude-user");
        std::fs::create_dir_all(&user).unwrap();
        let task = gizai_lib::test_task(&pc.st, repo.to_str().unwrap(), "backend");
        tasks::update(&pc.st.db, &pc.st.you_id, &task, TaskPatch { description_md: Some(text.into()), ..Default::default() }).unwrap();
        let mut list: Vec<Cli> = gizai_core::clis::list(&pc.st.db).unwrap();
        list.push(Cli { name: "Claude Code (fake)".into(), kind: "claude_code".into(), command: FAKE_CLAUDE.into(),
                        env: vec![format!("CLAUDE_CONFIG_DIR={}", user.display())], ..Default::default() });
        let cli = gizai_lib::clis::save(&pc.st, list).unwrap().into_iter().find(|c| c.cli.name == "Claude Code (fake)").unwrap().cli.id;
        let (_, agent) = team::all_agents(&pc.st.db).unwrap().into_iter().find(|(_, m)| m.role_key == "backend").unwrap();
        team::update_agent(&pc.st.db, &pc.st.you_id, &agent.actor_id, AgentInput { name: agent.name.clone(), role_key: "backend".into(),
            adapter: cli, ..AgentInput::default() }).unwrap();
        (task, agent.name)
    }

    async fn ended(st: &AppState, run_id: &str) -> gizai_core::model::Run {
        let t0 = Instant::now();
        loop {
            let run = gizai_core::runs::get(&st.db, run_id).unwrap();
            if !matches!(run.status.as_str(), "queued" | "running" | "waiting_approval") && gizai_lib::runs::live(st).iter().all(|l| l.run_id != run_id) {
                return run;
            }
            assert!(t0.elapsed() < Duration::from_secs(30), "the run is still {}", run.status);
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_run_that_crashes_ends_failed_and_pushes_run_failed_to_the_phone_that_wants_it_only() {
        let f = FakeCloud::start().unwrap();
        let pc = pc(&f);
        let a = phone(&f, &pc, "Jef's iPhone", 0xa1);
        let b = phone(&f, &pc, "Jef's iPad", 0xb2);
        push_on(&pc, &a.id, true);
        push_on(&pc, &b.id, true);
        kinds_call(&pc, &a.id, json!({ "kinds": { "runFailed": true } })).unwrap();
        let (task, agent) = card_on_fake(&pc, "Build it.\nFAKE_CRASH");
        let (run_id, _done) = gizai_lib::runs::start(&pc.st, &task, None, None, "manual").await.unwrap();
        let run = ended(&pc.st, &run_id).await;
        assert_eq!(run.status, "failed", "{run:?}");
        let got = pushes_to(&f, &pc, &a, 1);
        assert_eq!((got[0].kind.as_str(), got[0].title.clone(), got[0].url.clone()),
                   ("runFailed", format!("PC: {}: {agent}'s run failed", pc.ident(&task)), format!("#/task/{task}")));
        assert!(opened(&f, &pc, &b).iter().all(|p| p.kind != "runFailed"), "b has A run failed off");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_agents_question_pushes_agent_asks_that_opens_it_under_waiting_for_you_unless_its_switch_is_off() {
        let f = FakeCloud::start().unwrap();
        let pc = pc(&f);
        let a = phone(&f, &pc, "Jef's iPhone", 0xa1);
        let b = phone(&f, &pc, "Jef's iPad", 0xb2);
        push_on(&pc, &a.id, true);
        push_on(&pc, &b.id, true);
        kinds_call(&pc, &b.id, json!({ "kinds": { "agentAsks": false } })).unwrap();
        notifications::look(&pc.st);
        let (task, agent) = card_on_fake(&pc, "Run the tests.\nFAKE_ASK Bash\nFAKE_ASK_DONE");
        let (run_id, _done) = gizai_lib::runs::start(&pc.st, &task, None, None, "manual").await.unwrap();
        let t0 = Instant::now();
        while gizai_lib::runs::open_asks(&pc.st).is_empty() {
            assert!(t0.elapsed() < Duration::from_secs(20), "no question came");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        notifications::look(&pc.st);
        let got = pushes_to(&f, &pc, &a, 1);
        assert_eq!((got[0].kind.as_str(), got[0].title.clone(), got[0].url.clone()),
                   ("agentAsks", format!("PC: {}: {agent} asks to run a command", pc.ident(&task)), format!("#/waiting/permission:{run_id}:fake-ask-1")));
        assert_eq!(got[0].body, "npm test");
        assert!(opened(&f, &pc, &b).is_empty(), "b has An agent asks to run something off");
        // a tap may open it: the PWA's safeUrl keeps #/waiting/<id> (src/web/push.ts)
        gizai_lib::runs::answer(&pc.st, &run_id, "fake-ask-1", "allow").unwrap();
        ended(&pc.st, &run_id).await;
    }
}
