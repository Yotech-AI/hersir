//! HT-127: the app's side of the one keychain item. Which old items still move in is kept in the setting
//! `keychain_left_to_move` (`keychain::Left`), so the move runs once; after a Deny, `keychain_status` says so with the
//! card's line and `keychain_try_again` asks once more; Bitbucket shows that line as it is. The state's keychain is a
//! fake over keychains in memory, set by the test itself: never the system's, never the QA file.
#[path = "../support/data_lock.rs"]
mod data_lock;

use std::sync::{Arc, Mutex};

use gizai_agents::secrets::{DENIED, ITEM, Keychain, MemoryKeychain, MoveIn, OneItem, SAID_NO};
use gizai_core::settings;
use gizai_lib::AppState;
use gizai_lib::keychain::{self, LEFT_KEY, Left};
use serde_json::json;

/// A keychain in memory that counts the reads of the one item and says no while `deny` is on.
#[derive(Default)]
struct Fake {
    inner: MemoryKeychain,
    deny: Mutex<bool>,
    item_reads: Mutex<usize>,
    reads: Mutex<usize>,
}

impl Fake {
    fn item_reads(&self) -> usize {
        *self.item_reads.lock().unwrap()
    }
    fn reads(&self) -> usize {
        *self.reads.lock().unwrap()
    }
}

impl Keychain for Fake {
    fn get(&self, key: &str) -> Result<Option<String>, String> {
        *self.reads.lock().unwrap() += 1;
        if key == ITEM {
            *self.item_reads.lock().unwrap() += 1;
        }
        if *self.deny.lock().unwrap() {
            return Err(DENIED.into());
        }
        self.inner.get(key)
    }
    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        if *self.deny.lock().unwrap() {
            return Err(DENIED.into());
        }
        self.inner.set(key, value)
    }
    fn delete(&self, key: &str) -> Result<(), String> {
        self.inner.delete(key)
    }
}

/// A state whose keychain is the one item over `store` (hersir) and `old` (gizai), moving in what the database says.
fn state(dir: &std::path::Path, store: &Arc<Fake>, old: &Arc<Fake>) -> AppState {
    let mut st = gizai_lib::test_state(dir);
    st.keychain = Arc::new(OneItem::new(store.clone(), old.clone()).moving(Arc::new(Left::new(st.db.clone()))));
    st
}

fn signed_in_to_cloud(st: &AppState, account: &str) {
    settings::set(&st.db, gizai_lib::cloud::ACCOUNT_KEY, &json!({"id": account})).unwrap();
}

#[test]
fn the_keys_to_move_are_hersir_clouds_three_for_its_account_and_bitbucket_s_login() {
    let tmp = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(tmp.path());
    assert_eq!(keychain::known_keys(&st.db), vec!["bitbucket/login"], "not signed in to Hersir Cloud");
    settings::set(&st.db, gizai_lib::cloud::ACCOUNT_KEY, &json!(null)).unwrap();
    assert_eq!(keychain::known_keys(&st.db), vec!["bitbucket/login"], "signed out");
    signed_in_to_cloud(&st, "acc-1");
    assert_eq!(keychain::known_keys(&st.db), vec!["cloud/acc-1/token", "cloud/acc-1/key", "cloud/acc-1/device", "bitbucket/login"]);
    assert_eq!(gizai_lib::cloud::keychain_key("acc-1", "token"), "cloud/acc-1/token");

    // until the move ran, every key it knows; then what it kept
    let left = Left::new(st.db.clone());
    assert_eq!(left.left().unwrap().len(), 4);
    left.keep_left(&["bitbucket/login".to_string()]).unwrap();
    assert_eq!(left.left().unwrap(), vec!["bitbucket/login"]);
    left.keep_left(&[]).unwrap();
    assert!(left.left().unwrap().is_empty(), "done: never again");
    assert_eq!(settings::get::<Vec<String>>(&st.db, LEFT_KEY).unwrap(), Some(vec![]));
    assert_eq!(LEFT_KEY, "keychain_left_to_move");
    assert!(gizai_core::scope::THIS_COMPUTER.contains(&LEFT_KEY), "this computer's own: a restore never brings another's");
}

#[test]
fn after_the_update_cloud_and_bitbucket_secrets_move_into_the_one_item_once_and_the_old_items_stay() {
    let tmp = tempfile::tempdir().unwrap();
    let (store, old) = (Arc::new(Fake::default()), Arc::new(Fake::default()));
    store.inner.set("cloud/acc-1/token", "tok").unwrap();
    store.inner.set("cloud/acc-1/key", "key").unwrap();
    store.inner.set("cloud/acc-1/device", "dev").unwrap();
    old.inner.set("bitbucket/login", r#"{"email":"me@example.com","token":"bb"}"#).unwrap();
    let st = state(tmp.path(), &store, &old);
    signed_in_to_cloud(&st, "acc-1");

    assert_eq!(st.keychain.get("cloud/acc-1/key").unwrap().as_deref(), Some("key"));
    assert_eq!(st.keychain.get("bitbucket/login").unwrap().as_deref(), Some(r#"{"email":"me@example.com","token":"bb"}"#));
    assert_eq!(settings::get::<Vec<String>>(&st.db, LEFT_KEY).unwrap(), Some(vec![]), "the move is done");
    let item: serde_json::Value = serde_json::from_str(&store.inner.get(ITEM).unwrap().unwrap()).unwrap();
    assert_eq!(item, json!({"cloud/acc-1/token": "tok", "cloud/acc-1/key": "key", "cloud/acc-1/device": "dev",
                            "bitbucket/login": r#"{"email":"me@example.com","token":"bb"}"#}));
    assert_eq!(store.inner.get("cloud/acc-1/token").unwrap().as_deref(), Some("tok"), "the old items stay");
    assert!(old.inner.get("bitbucket/login").unwrap().is_some());
    assert_eq!(keychain::status(&st), keychain::KeychainStatus { said_no: false, message: None });

    // the next start on the same data: one read, the one item's
    let reads = store.reads();
    drop(st);
    data_lock::released_blocking(&tmp.path().join("data"));
    let st2 = state(tmp.path(), &store, &old);
    assert_eq!(st2.keychain.get("cloud/acc-1/device").unwrap().as_deref(), Some("dev"));
    assert_eq!(store.reads() - reads, 1);
}

#[tokio::test]
async fn a_deny_shows_the_line_on_bitbucket_asks_no_more_and_try_again_asks_once() {
    let tmp = tempfile::tempdir().unwrap();
    let (store, old) = (Arc::new(Fake::default()), Arc::new(Fake::default()));
    store.inner.set(ITEM, r#"{"bitbucket/login":"{\"email\":\"me@example.com\",\"token\":\"\"}"}"#).unwrap();
    *store.deny.lock().unwrap() = true;
    let st = state(tmp.path(), &store, &old);
    settings::set(&st.db, LEFT_KEY, &Vec::<String>::new()).unwrap();

    assert_eq!(keychain::status(&st), keychain::KeychainStatus { said_no: false, message: None }, "status never asks");
    assert_eq!(store.reads(), 0);

    // Bitbucket's status: the card's line, as it is, with no fix of its own after it
    let bb = gizai_lib::bitbucket::status(&st).await;
    let problem = bb.account_problem.expect("a problem");
    assert_eq!(problem.what, SAID_NO);
    assert_eq!(problem.fix, None);
    assert_eq!(keychain::status(&st), keychain::KeychainStatus { said_no: true, message: Some(SAID_NO.to_string()) });

    // nothing asks again: Bitbucket, Hersir Cloud's status, the status line
    for _ in 0..20 {
        let _ = gizai_lib::bitbucket::status(&st).await;
        let _ = gizai_lib::cloud::status(&st);
        let _ = keychain::status(&st);
    }
    assert_eq!(store.item_reads(), 1, "one prompt");

    // Try again, still no: one more read, the line stays
    let again = keychain::try_again(&st);
    assert_eq!(again, keychain::KeychainStatus { said_no: true, message: Some(SAID_NO.to_string()) });
    assert_eq!(store.item_reads(), 2);

    // Try again after Allow: the login is there
    *store.deny.lock().unwrap() = false;
    assert_eq!(keychain::try_again(&st), keychain::KeychainStatus { said_no: false, message: None });
    assert_eq!(store.item_reads(), 3);
    assert_eq!(gizai_agents::bitbucket::saved_login(st.keychain.as_ref()).unwrap().unwrap().email, "me@example.com");
    assert_eq!(store.item_reads(), 3, "from memory");
}

#[test]
fn the_keychain_commands_are_the_host_s_own() {
    let dispatch = include_str!("../../src/remote/dispatch.rs");
    let host_only = &dispatch[dispatch.find("pub const HOST_ONLY").unwrap()..];
    let host_only = &host_only[..host_only.find("];").unwrap()];
    assert!(host_only.contains("\"keychain_status\"") && host_only.contains("\"keychain_try_again\""));
}
