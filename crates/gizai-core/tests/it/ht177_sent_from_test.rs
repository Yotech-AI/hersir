// HT-177 QA: a message of yours written on another device of your account keeps that device in its meta,
// `{"device": {"id", "name"}}` (`chat::with_device`), sent or queued, next to what the meta holds already (picks, an answer);
// one written on this computer (None) keeps its meta as it is. `chat::sent_from` reads it back. No new column: the
// schema version stays.
use gizai_core::chat::{self, NewMessage, SentFrom};
use gizai_core::db::Db;
use gizai_core::model::*;
use gizai_core::{seed, team};
use serde_json::json;

fn from(id: &str, name: &str) -> SentFrom {
    SentFrom { id: id.into(), name: name.into() }
}

#[test]
fn with_device_adds_the_device_and_keeps_the_rest_and_none_leaves_the_meta_as_it_is() {
    assert_eq!(chat::DEVICE, "device");
    assert_eq!(chat::with_device(None, Some(&from("phone-1", "iPhone"))), Some(json!({"device": {"id": "phone-1", "name": "iPhone"}})));
    // what the meta holds already stays
    let picks = json!({"answers": "m1", "picks": [{"project": "KADE"}]});
    assert_eq!(chat::with_device(Some(picks.clone()), Some(&from("pc", "linux pc"))),
               Some(json!({"answers": "m1", "picks": [{"project": "KADE"}], "device": {"id": "pc", "name": "linux pc"}})));
    // this computer (None): the meta as it was, also none
    assert_eq!(chat::with_device(Some(picks.clone()), None), Some(picks.clone()));
    assert_eq!(chat::with_device(None, None), None);
    // a device without an id counts as none
    assert_eq!(chat::with_device(None, Some(&from("  ", "iPhone"))), None);
    // the id is trimmed and lower case, the name trimmed, and an empty name is the id's
    assert_eq!(chat::with_device(None, Some(&from(" PC-ABC ", "  linux pc  "))), Some(json!({"device": {"id": "pc-abc", "name": "linux pc"}})));
    assert_eq!(chat::with_device(None, Some(&from("pc", "   "))), Some(json!({"device": {"id": "pc", "name": "pc"}})));
    // the name is cut at 255 characters
    let long = "x".repeat(400);
    let v = chat::with_device(None, Some(&from("pc", &long))).unwrap();
    assert_eq!(v["device"]["name"].as_str().unwrap().chars().count(), 255);
}

#[test]
fn sent_from_reads_the_device_back_and_none_without_one() {
    let meta = chat::with_device(Some(json!({"answers": "m1"})), Some(&from("pc", "linux pc")));
    assert_eq!(chat::sent_from(meta.as_ref()), Some(from("pc", "linux pc")));
    for other in [json!({}), json!({"from": "claude-desktop"}), json!({"device": null}), json!({"device": "pc"}), json!({"device": {"id": "pc"}})] {
        assert_eq!(chat::sent_from(Some(&other)), None, "{other}");
    }
    assert_eq!(chat::sent_from(None), None);
}

#[test]
fn a_sent_and_a_queued_message_keep_the_device_and_one_typed_here_has_none() {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(&dir.path().join("gizai.db")).unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let lead = team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true),
        ..Default::default() }).unwrap();
    let thread = chat::create_thread(&db, &s.you_id, &lead, "The chat").unwrap();
    let phone = chat::with_device(None, Some(&from("phone-1", "iPhone")));
    let sent = chat::add_message(&db, NewMessage { thread_id: thread.clone(), role: "user".into(), author_id: Some(s.you_id.clone()),
        body_md: Some("From the phone".into()), meta: phone.clone(), ..Default::default() }).unwrap();
    let typed = chat::add_message(&db, NewMessage { thread_id: thread.clone(), role: "user".into(), author_id: Some(s.you_id.clone()),
        body_md: Some("Typed here".into()), meta: chat::with_device(None, None), ..Default::default() }).unwrap();
    let all = chat::messages(&db, &thread).unwrap();
    let got: Vec<(String, Option<SentFrom>)> = all.iter().map(|m| (m.id.clone(), chat::sent_from(m.meta.as_ref()))).collect();
    assert_eq!(got, [(sent.id.clone(), Some(from("phone-1", "iPhone"))), (typed.id.clone(), None)]);
    // what the Chat page gets
    assert_eq!(serde_json::to_value(&all[0]).unwrap()["meta"]["device"], json!({"id": "phone-1", "name": "iPhone"}));
    // queued, and after an edit
    let q = chat::enqueue_with_meta(&db, &s.you_id, &thread, "Queued on linux", &[], chat::with_device(None, Some(&from("pc", "linux pc"))).as_ref()).unwrap();
    assert_eq!(chat::sent_from(q.meta.as_ref()), Some(from("pc", "linux pc")));
    let edited = chat::edit_queued(&db, &s.you_id, &q.id, "Queued on linux, edited").unwrap();
    assert_eq!(chat::sent_from(edited.meta.as_ref()), Some(from("pc", "linux pc")), "an edit keeps it");
    assert_eq!(chat::sent_from(chat::queue(&db, &thread).unwrap()[0].meta.as_ref()), Some(from("pc", "linux pc")));
}
