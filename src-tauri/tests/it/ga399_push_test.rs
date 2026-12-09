//! GA-399 QA: the computer's side of the phone's pushes (`remote::push`, `notifications`), against GA-358's fake Hersir
//! Cloud. "PC" is the host, signed in with *Use from other devices* on; its phones are web devices (the PWA) that no
//! Hersir plays: each is registered on the account with a box key of the test's, paired with PC at Hersir Cloud
//! (`add_pair`), subscribed to pushes there (`set_push_subscription`), and in PC's `remote_devices` as pairing saves it,
//! push off. Every test records PC's desktop notifications instead of showing them.
//!
//! - `remote_push_set { on }` → `{ on }` turns pushes on and off for the calling device only, from any scope; bad
//!   arguments and a removed device change nothing.
//! - A paired phone with push on that isn't connected gets one `POST /push` when the Chief starts a Question chat (and
//!   an Approval chat), when the Chief answers, and when an answer leaves a call or a card waiting for your OK; a phone
//!   with push off gets none. Each opens with the phone's side of the push key to `{ kind, title, body, url, host }`
//!   with GA-321's frame N texts and PC's name.
//! - A second push of a kind to a phone within 30 seconds isn't sent; another kind, or another phone, still goes.
//! - A long title or body is cut, and no body over 2,048 bytes is posted.
//! - `leadAsks` and `leadAnswered` follow Settings → Notifications (and `leadAnswered`, as the desktop's, only while the
//!   window is out of sight); `approval` has no switch.
//! - `409 no_subscription` is skipped without a word to you, and its 30 seconds are given back.
//! - Nothing goes while *Use from other devices* is off.
//! - A connected device gets no push; once it left, it does. It turned push on itself, over its session.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use gizai_cloud_client::api::{Api, NewDevice};
use gizai_cloud_client::fake::{self, FakeCloud};
use gizai_cloud_client::keys::DeviceKeys;
use gizai_cloud_client::push::{self, Push};
use gizai_core::chat::{self, NewMessage};
use gizai_core::model::*;
use gizai_core::{pending, projects, tasks, team};
use gizai_lib::chat::TurnSummary;
use gizai_lib::cloud::{self, Config};
use gizai_lib::notifications::{self, Desktop, Notice, Switches};
use gizai_lib::remote::push::PushKind;
use gizai_lib::remote::{self, Caller, RemoteChange, dispatch};
use gizai_lib::{AppState, runs};
use serde_json::{Value, json};

const BAD_ARGS: &str = "remote_push_set needs \"on\": true or false.";

struct Pc {
    st: AppState,
    id: String,
    shown: Arc<Mutex<Vec<Notice>>>,
    away: Arc<AtomicBool>,
    lead: String,
    project: String,
    _dir: tempfile::TempDir,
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

/// A Hersir named `name` on new data, signed in to the fake, with a desktop that records what it shows (the window
/// away), project KADE and the Chief.
fn hersir(f: &FakeCloud, name: &str) -> Pc {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    st.cloud.set_config(Config { server: f.url().to_string(), client_id: cloud::CLIENT_ID.into(), entitlement_key: Some(f.entitlement_key()) });
    let (shown, away): (Arc<Mutex<Vec<Notice>>>, _) = (Arc::default(), Arc::new(AtomicBool::new(true)));
    let (s2, a2) = (shown.clone(), away.clone());
    st.desktop = Desktop { show: Arc::new(move |n| s2.lock().unwrap().push(n)), away: Arc::new(move || a2.load(Ordering::SeqCst)) };
    let name_now = name.to_string();
    st.db.write(None, move |w| {
        w.conn().execute("UPDATE devices SET name = ?1 WHERE is_self = 1", [&name_now])?;
        Ok(())
    }).unwrap();
    assert!(cloud::sign_in(&st, browser, Duration::from_secs(60)).expect("signed in").signed_in);
    let id = st.db.device_id().to_ascii_lowercase();
    let project = projects::create(&st.db, &st.you_id, ProjectInput { name: "Kade portal".into(), key: "KADE".into(), ..Default::default() }).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let lead = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    Pc { st, id, shown, away, lead, project, _dir: dir }
}

/// PC with *Use from other devices* on.
fn pc(f: &FakeCloud) -> Pc {
    let pc = hersir(f, "PC");
    remote::set(&pc.st, RemoteChange { on: Some(true), keep_awake: None }).unwrap();
    assert!(remote::is_on(&pc.st));
    pc
}

/// A web device paired with PC: on the account with box key `[seed; 32]`, paired and subscribed at Hersir Cloud, and in
/// PC's `remote_devices` with push off.
fn phone(f: &FakeCloud, pc: &Pc, name: &str, seed: u8) -> Phone {
    let secret = [seed; 32];
    let id = format!("0198f00d-0000-7000-8000-0000000000{seed:02x}");
    let keys = DeviceKeys::from_secrets(&[seed.wrapping_add(1); 32], &secret);
    Api::register(f.url(), &f.browser_token(&f.account().id), &NewDevice {
        device_id: id.clone(), name: name.into(), platform: "ios".into(), app_version: env!("CARGO_PKG_VERSION").into(),
        sign_pub: keys.sign_pub_b64(), box_pub: keys.box_pub_b64(), kind: "web".into(),
    }).expect("the phone registers");
    assert!(f.add_pair(&pc.id, &id), "paired at Hersir Cloud");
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

/// `remote_push_set` as `device` calls it in its session.
fn push_set(pc: &Pc, device: &str, args: Value) -> Result<Value, (String, String)> {
    let runner: dispatch::Runner = Arc::new(|_: &AppState, cmd: &str, _: Value| Err(format!("{cmd} isn't the session's")));
    let handler = dispatch::handler(runner);
    handler(&pc.st, &Caller { device_id: device.to_string(), name: "Jef's iPhone".into(), scope: "board".into() }, "remote_push_set", &args)
}

fn push_on(pc: &Pc, device: &str) -> bool {
    remote::pairing::device(&pc.st, device).expect("the device's row").push_on
}

/// PC's box key, as Hersir Cloud lists it: the phone's side of the push key uses it.
fn host_box_pub(f: &FakeCloud, pc: &Pc) -> [u8; 32] {
    let d = f.devices(&f.account().id).into_iter().find(|d| d.id.eq_ignore_ascii_case(&pc.id)).expect("PC on Hersir Cloud");
    STANDARD.decode(d.box_pub).unwrap().try_into().expect("32 bytes")
}

/// The pushes Hersir Cloud took for `phone` so far, each opened with the phone's side of the push key.
fn opened(f: &FakeCloud, pc: &Pc, phone: &Phone) -> Vec<Push> {
    let key = push::key(&phone.secret, &host_box_pub(f, pc), &pc.id, &phone.id).expect("the phone's push key");
    f.pushes().into_iter().filter(|p| p.to == phone.id).map(|p| {
        assert_eq!(p.from, pc.id);
        assert!(p.body.len() <= 2048, "sealed {} bytes", p.body.len());
        assert_eq!(&p.body[..3], b"HP1");
        push::open(&key, &p.body).expect("it opens with the phone's side of the push key")
    }).collect()
}

/// Waits until `phone` has `n` pushes, then a moment more to see that no other comes.
fn pushes_to(f: &FakeCloud, pc: &Pc, phone: &Phone, n: usize) -> Vec<Push> {
    until(&format!("{n} pushes to {}", phone.id), 15, || (f.pushes().iter().filter(|p| p.to == phone.id).count() >= n).then_some(()));
    std::thread::sleep(Duration::from_millis(400));
    let got = opened(f, pc, phone);
    assert_eq!(got.len(), n, "{got:#?}");
    got
}

fn post_pushes(f: &FakeCloud) -> Vec<u16> {
    f.calls().into_iter().filter(|c| c.method == "POST" && c.path.ends_with("/push")).map(|c| c.status).collect()
}

fn of_kind<'a>(pushes: &'a [Push], kind: &str) -> &'a Push {
    pushes.iter().find(|p| p.kind == kind).unwrap_or_else(|| panic!("no {kind} push: {pushes:#?}"))
}

fn summary(status: &str) -> TurnSummary {
    TurnSummary { run_id: "r1".into(), status: status.into(), error: None }
}

impl Pc {
    fn card(&self, title: &str) -> String {
        tasks::create(&self.st.db, &self.st.you_id, TaskInput { project_id: self.project.clone(), title: title.into(), ..Default::default() }).unwrap()
    }
    fn ident(&self, id: &str) -> String {
        tasks::get(&self.st.db, id).unwrap().identifier
    }
    /// A chat with the Chief whose last answer is `answer`.
    fn chat(&self, title: &str, answer: &str) -> String {
        let thread = chat::create_thread(&self.st.db, &self.st.you_id, &self.lead, title).unwrap();
        chat::add_message(&self.st.db, NewMessage { thread_id: thread.clone(), role: "agent".into(), author_id: Some(self.lead.clone()),
            body_md: Some(answer.into()), ..Default::default() }).unwrap();
        thread
    }
    fn title(&self, thread: &str) -> String {
        chat::get_thread(&self.st.db, thread).unwrap().title
    }
    /// A call of the Chief's in `thread` that waits for your OK.
    fn pending_call(&self, thread: &str, body: &str) -> String {
        pending::keep(&self.st.db, pending::NewPending { thread_id: thread.into(), run_id: None, actor_id: self.lead.clone(),
            tool: "comment_on_task".into(), args: json!({ "task": "KADE-1", "body_md": body }), outside_tool: "mcp__otus__search".into(),
            note_key: None }).unwrap().id
    }
    fn set_switches(&self, s: Switches) {
        let mut all = runs::get_settings(&self.st);
        all.notifications = s;
        runs::save_settings(&self.st, &all).unwrap();
    }
    fn shown(&self) -> Vec<String> {
        self.shown.lock().unwrap().iter().map(|n| n.title.clone()).collect()
    }
}

// ---- remote_push_set ----

#[test]
fn remote_push_set_turns_pushes_on_and_off_for_the_calling_device_only() {
    let f = FakeCloud::start().unwrap();
    let pc = pc(&f);
    let a = phone(&f, &pc, "Jef's iPhone", 0xa1);
    let b = phone(&f, &pc, "Jef's iPad", 0xb2);
    assert!(dispatch::SESSION.contains(&"remote_push_set"), "a session command every device may call");
    assert!(!push_on(&pc, &a.id) && !push_on(&pc, &b.id), "paired with push off");

    // the calling device only, word for word: { on } → { on }; a *Board and chat only* device may too
    assert_eq!(push_set(&pc, &a.id, json!({ "on": true })), Ok(json!({ "on": true })));
    assert!(push_on(&pc, &a.id));
    assert!(!push_on(&pc, &b.id), "the other phone stays off");
    let status = remote::status(&pc.st).devices;
    let shows = |id: &str| status.iter().find(|d| d.id == id).unwrap().push;
    assert!(shows(&a.id) && !shows(&b.id), "Use from other devices shows it");

    assert_eq!(push_set(&pc, &b.id, json!({ "on": true })), Ok(json!({ "on": true })));
    assert_eq!(push_set(&pc, &a.id, json!({ "on": false })), Ok(json!({ "on": false })));
    assert!(!push_on(&pc, &a.id) && push_on(&pc, &b.id));
    // the same again changes nothing; the caller's id in capitals is the same device
    assert_eq!(push_set(&pc, &a.id, json!({ "on": false })), Ok(json!({ "on": false })));
    assert_eq!(push_set(&pc, &a.id.to_ascii_uppercase(), json!({ "on": true })), Ok(json!({ "on": true })));
    assert!(push_on(&pc, &a.id) && push_on(&pc, &b.id));

    // bad arguments: refused with the sentence, nothing changes
    for bad in [json!({}), json!({ "on": "false" }), json!({ "on": 0 }), json!({ "on": null }), json!(null)] {
        assert_eq!(push_set(&pc, &a.id, bad.clone()), Err((BAD_ARGS.to_string(), "failed".to_string())), "{bad}");
    }
    assert!(push_on(&pc, &a.id) && push_on(&pc, &b.id));

    // a device that isn't paired, or was removed: refused, no row changes
    let stranger = "0198f00d-0000-7000-8000-0000000000ff";
    assert_eq!(push_set(&pc, stranger, json!({ "on": true })), Err(("This device was removed from PC.".to_string(), "refused".to_string())));
    let gone = b.id.clone();
    pc.st.db.write(None, move |w| {
        w.conn().execute("UPDATE remote_devices SET removed_at = 5 WHERE device_id = ?1", [&gone])?;
        Ok(())
    }).unwrap();
    assert_eq!(push_set(&pc, &b.id, json!({ "on": false })).unwrap_err().1, "refused");
    assert!(push_on(&pc, &b.id), "a removed device's row isn't changed");
    assert!(push_on(&pc, &a.id));
}

// ---- what sends a push, and what it says ----

#[test]
fn a_phone_with_push_on_and_not_connected_gets_one_sealed_push_when_the_chief_asks_answers_and_waits_for_your_ok() {
    let f = FakeCloud::start().unwrap();
    let pc = pc(&f);
    let phone = phone(&f, &pc, "Jef's iPhone", 0xa1);
    let off = phone_off(&f, &pc);
    push_set(&pc, &phone.id, json!({ "on": true })).unwrap();
    assert!(notifications::look(&pc.st).is_empty(), "the first look takes in what is there");
    assert!(f.pushes().is_empty());

    // the Chief starts a Question chat: leadAsks
    let card = pc.card("Login page");
    let (question, _) = chat::start_lead_chat(&pc.st.db, &pc.lead, "Which API for the login?", "question", &[card.clone()], "Old or new?", None).unwrap();
    let sent = notifications::look(&pc.st);
    assert_eq!(sent.len(), 1, "the desktop's own notification is still there: {sent:?}");
    let got = pushes_to(&f, &pc, &phone, 1);
    assert_eq!(got[0], Push {
        kind: "leadAsks".into(),
        title: "PC: The Chief asks: Which API for the login?".into(),
        body: format!("Question about {}", pc.ident(&card)),
        url: format!("#/chat/{question}"),
        host: pc.id.clone(),
    });
    assert_eq!(post_pushes(&f), [202], "one POST /push, for the phone with push on only");

    // the Chief answers, and the answer leaves a call waiting for your OK: leadAnswered and approval
    let thread = pc.chat("Plan the login page", &format!("Here is the plan: {}", "step ".repeat(60)));
    pc.pending_call(&thread, "Shall I comment?");
    let title = pc.title(&thread);
    let n = notifications::answered(&pc.st, &thread, &summary("succeeded")).expect("the desktop's notification");
    assert_eq!(n.title, format!("The Chief answered: {title}"));
    let got = pushes_to(&f, &pc, &phone, 3);
    let answered = of_kind(&got, "leadAnswered");
    assert_eq!((answered.title.as_str(), answered.url.as_str(), answered.host.as_str()),
               (format!("PC: The Chief answered: {title}").as_str(), format!("#/chat/{thread}").as_str(), pc.id.as_str()));
    assert_eq!(answered.body, n.body, "the answer's start, as the desktop says it");
    assert!(answered.body.starts_with("Here is the plan: step") && answered.body.ends_with('…') && answered.body.chars().count() <= 161, "{:?}", answered.body);
    assert_eq!(of_kind(&got, "approval"), &Push {
        kind: "approval".into(),
        title: format!("PC: The Chief waits for your OK: {title}"),
        body: "1 action to approve or discard".into(),
        url: format!("#/chat/{thread}"),
        host: pc.id.clone(),
    });
    assert_eq!(post_pushes(&f), [202, 202, 202], "one POST /push each");
    assert!(f.pushes().iter().all(|p| p.to == phone.id), "the phone with push off gets none");
    assert!(opened(&f, &pc, &off).is_empty());
    // what the phone heard isn't on the desktop: there "The Chief waits for your OK" is the Inbox's
    assert!(!pc.shown().iter().any(|t| t.starts_with("PC:") || t.starts_with("The Chief waits")), "{:?}", pc.shown());
}

/// A second phone, paired and subscribed, that has push off.
fn phone_off(f: &FakeCloud, pc: &Pc) -> Phone {
    let p = phone(f, pc, "Jef's old iPhone", 0x0f);
    assert!(!push_on(pc, &p.id));
    p
}

#[test]
fn an_approval_chat_sends_leadasks_and_two_calls_and_a_card_on_hold_for_your_ok_say_so_in_the_approval_push() {
    let f = FakeCloud::start().unwrap();
    let pc = pc(&f);
    let phone = phone(&f, &pc, "Jef's iPhone", 0xa1);
    push_set(&pc, &phone.id, json!({ "on": true })).unwrap();
    notifications::look(&pc.st);

    let review = pc.card("Release branch");
    let (approval, _) = chat::start_lead_chat(&pc.st.db, &pc.lead, "Merge the release branch", "approval", &[review.clone()], "May I merge?", None).unwrap();
    notifications::look(&pc.st);
    let got = pushes_to(&f, &pc, &phone, 1);
    assert_eq!((got[0].kind.as_str(), got[0].title.as_str(), got[0].body.clone(), got[0].url.clone()),
               ("leadAsks", "PC: The Chief asks: Merge the release branch", format!("Approval for {}", pc.ident(&review)), format!("#/chat/{approval}")));

    // two calls, and a card the Chief's update_task put on the hold that waits for your OK
    pc.away.store(false, Ordering::SeqCst);
    let thread = pc.chat("Release notes", "I need your OK for these.");
    pc.pending_call(&thread, "first");
    pc.pending_call(&thread, "second");
    let held = pc.card("Ship the notes");
    tasks::update(&pc.st.db, &pc.st.you_id, &held, TaskPatch { hold: Some("needs_decision".into()), hold_kind: Some(HOLD_WAITING_FOR_OK.into()),
        hold_reason: Some("May I ship?".into()), ..Default::default() }).unwrap();
    let hold_at = tasks::get(&pc.st.db, &held).unwrap().hold_at;
    let result = json!({ "task": { "id": held, "hold_at": hold_at }, "on_hold": HOLD_WAITING_FOR_OK }).to_string();
    chat::add_message(&pc.st.db, NewMessage { thread_id: thread.clone(), role: "tool".into(), author_id: Some(pc.lead.clone()),
        tool_name: Some("mcp__hersir__update_task".into()), tool: Some(json!({ "result": result })), ..Default::default() }).unwrap();
    assert_eq!(notifications::answered(&pc.st, &thread, &summary("succeeded")), None, "the window is in sight: no desktop notification");
    let got = pushes_to(&f, &pc, &phone, 2);
    assert!(!got.iter().any(|p| p.kind == "leadAnswered"), "leadAnswered only while the window is out of sight: {got:#?}");
    let ok = of_kind(&got, "approval");
    assert_eq!(ok.title, format!("PC: The Chief waits for your OK: {}", pc.title(&thread)));
    assert_eq!(ok.body, format!("2 actions to approve or discard · {} waits on hold for your OK", pc.ident(&held)));
    assert_eq!(ok.url, format!("#/chat/{thread}"));
}

// ---- 30 seconds, 409 and 2,048 bytes ----

#[test]
fn a_second_push_of_a_kind_within_30_seconds_isnt_sent_and_another_kind_or_phone_still_goes() {
    let f = FakeCloud::start().unwrap();
    let pc = pc(&f);
    let a = phone(&f, &pc, "Jef's iPhone", 0xa1);
    push_set(&pc, &a.id, json!({ "on": true })).unwrap();
    assert_eq!(remote::push::EVERY, Duration::from_secs(30));

    assert_eq!(remote::push::send(&pc.st, PushKind::LeadAsks, "The Chief asks: One", "Question about KADE-1", "#/chat/one"), [a.id.clone()]);
    pushes_to(&f, &pc, &a, 1);
    // the same kind again at once: not sent
    assert!(remote::push::send(&pc.st, PushKind::LeadAsks, "The Chief asks: Two", "Question about KADE-2", "#/chat/two").is_empty());
    // also through notifications: a new Question chat shows on the desktop, but the phone hears nothing more
    notifications::look(&pc.st);
    let card = pc.card("Login page");
    chat::start_lead_chat(&pc.st.db, &pc.lead, "Which API for the login?", "question", &[card], "Old or new?", None).unwrap();
    assert_eq!(notifications::look(&pc.st).len(), 1);
    let got = pushes_to(&f, &pc, &a, 1);
    assert_eq!(got[0].title, "PC: The Chief asks: One");

    // another kind goes; and a phone that turns push on now gets its own first leadAsks
    assert_eq!(remote::push::send(&pc.st, PushKind::LeadAnswered, "The Chief answered: One", "Yes.", "#/chat/one"), [a.id.clone()]);
    let b = phone(&f, &pc, "Jef's iPad", 0xb2);
    push_set(&pc, &b.id, json!({ "on": true })).unwrap();
    assert_eq!(remote::push::send(&pc.st, PushKind::LeadAsks, "The Chief asks: Three", "Question about KADE-3", "#/chat/three"), [b.id.clone()]);
    assert_eq!(remote::push::send(&pc.st, PushKind::Approval, "The Chief waits for your OK: One", "1 action to approve or discard", "#/chat/one"),
               [a.id.clone(), b.id.clone()]);
    let got = pushes_to(&f, &pc, &a, 3);
    let mut kinds: Vec<&str> = got.iter().map(|p| p.kind.as_str()).collect();
    kinds.sort();
    assert_eq!(kinds, ["approval", "leadAnswered", "leadAsks"]);
    // each send is posted on a thread of its own, so the two may reach Hersir Cloud in either order
    let got = pushes_to(&f, &pc, &b, 2);
    assert_eq!(of_kind(&got, "leadAsks").title, "PC: The Chief asks: Three");
    assert_eq!(of_kind(&got, "approval").title, "PC: The Chief waits for your OK: One");
    assert!(remote::push::send(&pc.st, PushKind::Approval, "again", "", "#/chat/one").is_empty());
    // the iPad hasn't had a leadAnswered yet: it gets one, the iPhone (within 30 seconds of its own) doesn't
    assert_eq!(remote::push::send(&pc.st, PushKind::LeadAnswered, "again", "", "#/chat/one"), [b.id.clone()]);
    pushes_to(&f, &pc, &b, 3);
    pushes_to(&f, &pc, &a, 3);
}

#[test]
fn a_409_no_subscription_is_skipped_without_a_word_to_you_and_its_30_seconds_are_given_back() {
    let f = FakeCloud::start().unwrap();
    let pc = pc(&f);
    let a = phone(&f, &pc, "Jef's iPhone", 0xa1);
    push_set(&pc, &a.id, json!({ "on": true })).unwrap();
    let heard: Arc<Mutex<Vec<String>>> = Arc::default();
    let h = heard.clone();
    let mut st = pc.st.clone();
    st.notify = Arc::new(move |n: runs::Note| h.lock().unwrap().push(n.event().0.to_string()));
    let shown_before = pc.shown().len();

    // no subscription at Hersir Cloud: 409, nothing kept, nothing shown or said
    f.set_push_subscription(&a.id, false);
    assert_eq!(remote::push::send(&st, PushKind::Approval, "The Chief waits for your OK: Release notes", "1 action to approve or discard", "#/chat/x"), [a.id.clone()]);
    until("Hersir Cloud answers 409", 15, || post_pushes(&f).contains(&409).then_some(()));
    std::thread::sleep(Duration::from_millis(300));
    assert!(f.pushes().is_empty());
    assert_eq!(pc.shown().len(), shown_before, "no desktop notification about it");
    assert!(heard.lock().unwrap().is_empty(), "nothing goes to the window: {:?}", heard.lock().unwrap());

    // the phone subscribes again: the next push of that kind goes at once
    f.set_push_subscription(&a.id, true);
    assert_eq!(remote::push::send(&st, PushKind::Approval, "The Chief waits for your OK: Release notes", "1 action to approve or discard", "#/chat/x"), [a.id.clone()]);
    let got = pushes_to(&f, &pc, &a, 1);
    assert_eq!(got[0].kind, "approval");

    // the push service dropped it: 409 again, skipped the same way
    f.push_gone_next(&a.id);
    assert_eq!(remote::push::send(&st, PushKind::LeadAsks, "The Chief asks: One", "", "#/chat/y"), [a.id.clone()]);
    until("Hersir Cloud answers 409 again", 15, || (post_pushes(&f).iter().filter(|s| **s == 409).count() == 2).then_some(()));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(f.pushes().len(), 1);
    assert!(heard.lock().unwrap().is_empty());
    assert_eq!(pc.shown().len(), shown_before);
}

#[test]
fn a_long_title_or_body_is_cut_and_no_body_over_2048_bytes_is_posted() {
    let f = FakeCloud::start().unwrap();
    let pc = pc(&f);
    let a = phone(&f, &pc, "Jef's iPhone", 0xa1);
    push_set(&pc, &a.id, json!({ "on": true })).unwrap();

    let body = "Café opening hours, the new ones. ".repeat(150);
    remote::push::send(&pc.st, PushKind::LeadAnswered, "The Chief answered: Café", &body, "#/chat/long");
    let title = format!("The Chief asks: {}", "Release notes ".repeat(250));
    remote::push::send(&pc.st, PushKind::LeadAsks, &title, "Question about KADE-1", "#/chat/longer");
    let got = pushes_to(&f, &pc, &a, 2);
    assert!(f.pushes().iter().all(|p| p.body.len() <= 2048), "{:?}", f.pushes().iter().map(|p| p.body.len()).collect::<Vec<_>>());
    assert!(post_pushes(&f).iter().all(|s| *s == 202), "no POST /push refused: {:?}", post_pushes(&f));

    let answered = of_kind(&got, "leadAnswered");
    assert_eq!(answered.title, "PC: The Chief answered: Café", "the title stays when cutting the body is enough");
    assert!(answered.body.ends_with('…') && body.starts_with(answered.body.trim_end_matches('…')) && answered.body.len() > 1500, "{}", answered.body.len());
    let asks = of_kind(&got, "leadAsks");
    assert!(asks.title.starts_with("PC: The Chief asks: Release notes") && asks.title.ends_with('…'), "{}", asks.title.len());
    assert_eq!(asks.body, "", "the body goes before the title is cut");
    assert_eq!((asks.url.as_str(), asks.host.as_str()), ("#/chat/longer", pc.id.as_str()));
}

// ---- Settings → Notifications ----

#[test]
fn leadasks_and_leadanswered_follow_settings_notifications_and_approval_has_no_switch() {
    let f = FakeCloud::start().unwrap();
    let pc = pc(&f);
    let a = phone(&f, &pc, "Jef's iPhone", 0xa1);
    push_set(&pc, &a.id, json!({ "on": true })).unwrap();
    notifications::look(&pc.st);

    pc.set_switches(Switches { lead_asks: false, lead_answered: false, ..Switches::default() });
    let card = pc.card("Login page");
    chat::start_lead_chat(&pc.st.db, &pc.lead, "Which API for the login?", "question", &[card.clone()], "Old or new?", None).unwrap();
    assert!(notifications::look(&pc.st).is_empty(), "the desktop: off");
    let thread = pc.chat("Plan the login page", "Here is the plan.");
    pc.pending_call(&thread, "Shall I comment?");
    assert_eq!(notifications::answered(&pc.st, &thread, &summary("succeeded")), None, "the desktop: off");
    let got = pushes_to(&f, &pc, &a, 1);
    assert_eq!(got[0].kind, "approval", "only approval, which has no switch: {got:#?}");

    // switched on again: a new Question chat and the next answer go to the phone
    pc.set_switches(Switches::default());
    let other = pc.card("Profile page");
    let (q, _) = chat::start_lead_chat(&pc.st.db, &pc.lead, "Which avatar size?", "question", &[other], "Small or large?", None).unwrap();
    // the desktop also shows its Inbox's own "The Chief waits for your OK" now; the phone only hears the new chat
    let mut titles: Vec<String> = notifications::look(&pc.st).into_iter().map(|n| n.title).collect();
    titles.sort();
    assert_eq!(titles, [format!("The Chief asks: Which avatar size?"), format!("The Chief waits for your OK: {}", pc.title(&thread))]);
    assert!(notifications::answered(&pc.st, &thread, &summary("succeeded")).is_some());
    let got = pushes_to(&f, &pc, &a, 3);
    assert_eq!(of_kind(&got, "leadAsks").url, format!("#/chat/{q}"));
    assert_eq!(of_kind(&got, "leadAnswered").title, format!("PC: The Chief answered: {}", pc.title(&thread)));
}

#[test]
fn nothing_goes_while_use_from_other_devices_is_off_and_a_failed_answer_says_the_chief_couldnt_answer() {
    let f = FakeCloud::start().unwrap();
    let pc = pc(&f);
    let a = phone(&f, &pc, "Jef's iPhone", 0xa1);
    push_set(&pc, &a.id, json!({ "on": true })).unwrap();
    notifications::look(&pc.st);

    remote::set(&pc.st, RemoteChange { on: Some(false), keep_awake: None }).unwrap();
    assert!(!remote::push::wanted(&pc.st));
    assert!(remote::push::send(&pc.st, PushKind::LeadAsks, "The Chief asks: x", "", "#/chat/x").is_empty());
    let card = pc.card("Login page");
    chat::start_lead_chat(&pc.st.db, &pc.lead, "Which API for the login?", "question", &[card], "Old or new?", None).unwrap();
    assert_eq!(notifications::look(&pc.st).len(), 1, "the desktop still hears it");
    let thread = pc.chat("Plan the login page", "Here is the plan.");
    pc.pending_call(&thread, "Shall I comment?");
    assert!(notifications::answered(&pc.st, &thread, &summary("succeeded")).is_some());
    std::thread::sleep(Duration::from_millis(400));
    assert!(post_pushes(&f).is_empty(), "no POST /push while Use from other devices is off");

    // on again: "The Chief couldn't answer" with why
    remote::set(&pc.st, RemoteChange { on: Some(true), keep_awake: None }).unwrap();
    let failed = TurnSummary { run_id: "r2".into(), status: "failed".into(), error: Some("API Error: 500 the fake failed".into()) };
    notifications::answered(&pc.st, &thread, &failed).expect("the desktop's");
    let got = pushes_to(&f, &pc, &a, 2);
    let n = of_kind(&got, "leadAnswered");
    assert_eq!((n.title.clone(), n.body.as_str()), (format!("PC: The Chief couldn't answer: {}", pc.title(&thread)), "API Error: 500 the fake failed"));
    assert_eq!(of_kind(&got, "approval").body, "1 action to approve or discard", "the call that waited while off is new to the phone");
}

// ---- a connected device ----

#[test]
fn a_connected_device_gets_no_push_and_once_it_left_it_does_and_it_turned_push_on_over_its_session() {
    let f = FakeCloud::start().unwrap();
    let pc = pc(&f);
    let web = phone(&f, &pc, "Jef's iPhone", 0xa1);
    let mac = hersir(&f, "MacBook");
    let runner: dispatch::Runner = Arc::new(|_: &AppState, cmd: &str, _: Value| Err(format!("{cmd} isn't the session's")));
    pc.st.remote.set_handler(dispatch::handler(runner));
    let start = |h: &Pc| {
        remote::start(&h.st);
        until("the doorbell connects", 30, || (h.st.remote.connected() && f.online(&h.id)).then_some(()));
    };
    start(&pc);
    start(&mac);
    let p = remote::pairing::start(&pc.st).unwrap();
    let (st, code) = (mac.st.clone(), p.code.clone());
    let joining = std::thread::spawn(move || remote::pairing::pair(&st, &code, None));
    until("PC hears MacBook join", 30, || remote::status(&pc.st).pairing.and_then(|p| p.joined));
    remote::pairing::answer(&pc.st, &p.pairing_id, true, "board").unwrap();
    joining.join().unwrap().expect("MacBook paired");
    until("MacBook shows PC connected", 30, || remote::host_list(&mac.st).into_iter().find(|x| x.id == pc.id && x.state == "connected"));

    // MacBook turns push on in its own session: its row only
    let on = remote::noise::call(&mac.st, &pc.id, "remote_push_set", &json!({ "on": true }), Duration::from_secs(30));
    assert_eq!(on, Ok(json!({ "on": true })));
    assert!(push_on(&pc, &mac.id));
    assert!(!push_on(&pc, &web.id), "the phone's own switch stays off");
    until("PC shows MacBook connected", 30, || remote::status(&pc.st).devices.into_iter().find(|d| d.id == mac.id && d.connected));

    // play a PWA in MacBook's place: a web device, subscribed
    let id = mac.id.clone();
    pc.st.db.write(None, move |w| {
        w.conn().execute("UPDATE remote_devices SET kind = 'web' WHERE device_id = ?1", [&id])?;
        Ok(())
    }).unwrap();
    f.set_push_subscription(&mac.id, true);
    assert!(remote::push::wanted(&pc.st));
    assert!(remote::push::recipients(&pc.st).is_empty(), "connected: it has the session");
    assert!(remote::push::send(&pc.st, PushKind::LeadAsks, "The Chief asks: x", "", "#/chat/x").is_empty());
    notifications::look(&pc.st);
    let card = pc.card("Login page");
    chat::start_lead_chat(&pc.st.db, &pc.lead, "Which API for the login?", "question", &[card], "Old or new?", None).unwrap();
    assert_eq!(notifications::look(&pc.st).len(), 1);
    std::thread::sleep(Duration::from_millis(400));
    assert!(post_pushes(&f).is_empty(), "no POST /push for a connected device");

    // MacBook goes: the next push goes to it
    remote::stop(&mac.st);
    f.disconnect(&mac.id);
    until("PC sees MacBook gone", 30, || remote::status(&pc.st).devices.into_iter().find(|d| d.id == mac.id && !d.connected));
    let to = until("a push goes to MacBook", 30, || {
        let ids = remote::push::send(&pc.st, PushKind::LeadAsks, "The Chief asks: Which API for the login?", "Question about KADE-1", "#/chat/q");
        (!ids.is_empty()).then_some(ids)
    });
    assert_eq!(to, [mac.id.clone()]);
    until("Hersir Cloud took it", 15, || f.pushes().iter().any(|p| p.to == mac.id).then_some(()));
    let sent = f.pushes();
    assert_eq!(sent.len(), 1);
    assert!(sent[0].body.starts_with(b"HP1") && sent[0].body.len() <= 2048);
}
