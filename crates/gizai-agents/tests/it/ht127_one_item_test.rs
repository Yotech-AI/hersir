//! HT-127: all of Hersir's secrets in one keychain item (`secrets::OneItem`: the service `hersir`, the account `secrets`),
//! read once per start and kept in memory, so macOS asks for the keychain password once at most. The old items, one per
//! key, move in once and stay; a Deny stops the asking until Try again. Here with a counting fake over a keychain in
//! memory, standing in for each service: never the system's keychain.
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Barrier, Mutex};
use std::thread;
use std::time::Duration;

use gizai_agents::secrets::{self, DENIED, ITEM, Keychain, MemoryKeychain, MoveIn, OneItem, SAID_NO};

/// A keychain in memory that counts what is asked of it, and can say no (`DENIED`) or fail on a key.
#[derive(Default)]
struct Counting {
    inner: MemoryKeychain,
    gets: Mutex<HashMap<String, usize>>,
    sets: Mutex<HashMap<String, usize>>,
    deletes: Mutex<HashMap<String, usize>>,
    /// Keys whose get or set says no, as in the keychain's prompt.
    deny: Mutex<HashSet<String>>,
    /// Keys whose get fails with another error (a locked keychain).
    fail: Mutex<HashSet<String>>,
    /// How long a get of the one item takes, as a prompt waits for you.
    slow: Mutex<Duration>,
}

impl Counting {
    fn gets(&self, key: &str) -> usize {
        self.gets.lock().unwrap().get(key).copied().unwrap_or(0)
    }
    fn all_gets(&self) -> usize {
        self.gets.lock().unwrap().values().sum()
    }
    fn sets(&self, key: &str) -> usize {
        self.sets.lock().unwrap().get(key).copied().unwrap_or(0)
    }
    fn all_deletes(&self) -> usize {
        self.deletes.lock().unwrap().values().sum()
    }
    fn deny(&self, key: &str, on: bool) {
        let mut d = self.deny.lock().unwrap();
        if on { d.insert(key.into()); } else { d.remove(key); }
    }
    fn fail(&self, key: &str, on: bool) {
        let mut f = self.fail.lock().unwrap();
        if on { f.insert(key.into()); } else { f.remove(key); }
    }
    /// The one item as stored: key → value.
    fn item(&self) -> BTreeMap<String, String> {
        match self.inner.get(ITEM).unwrap() {
            Some(text) => serde_json::from_str(&text).expect("the one item is a JSON object of texts"),
            None => BTreeMap::new(),
        }
    }
}

impl Keychain for Counting {
    fn get(&self, key: &str) -> Result<Option<String>, String> {
        *self.gets.lock().unwrap().entry(key.into()).or_default() += 1;
        if key == ITEM {
            let slow = *self.slow.lock().unwrap();
            thread::sleep(slow);
        }
        if self.deny.lock().unwrap().contains(key) {
            return Err(DENIED.into());
        }
        if self.fail.lock().unwrap().contains(key) {
            return Err("The keychain refused: it is locked: unlock it, then try again".into());
        }
        self.inner.get(key)
    }
    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        *self.sets.lock().unwrap().entry(key.into()).or_default() += 1;
        if self.deny.lock().unwrap().contains(key) {
            return Err(DENIED.into());
        }
        self.inner.set(key, value)
    }
    fn delete(&self, key: &str) -> Result<(), String> {
        *self.deletes.lock().unwrap().entry(key.into()).or_default() += 1;
        self.inner.delete(key)
    }
}

/// The app's list of keys still to move in, in memory: None until the first read after the update.
#[derive(Default)]
struct Left {
    keys: Mutex<Option<Vec<String>>>,
    known: Vec<String>,
    kept: Mutex<Vec<Vec<String>>>,
}

impl Left {
    fn knowing(keys: &[&str]) -> Arc<Left> {
        Arc::new(Left { known: keys.iter().map(|k| k.to_string()).collect(), ..Default::default() })
    }
    fn now(&self) -> Option<Vec<String>> {
        self.keys.lock().unwrap().clone()
    }
}

impl MoveIn for Left {
    fn left(&self) -> Result<Vec<String>, String> {
        Ok(self.keys.lock().unwrap().clone().unwrap_or_else(|| self.known.clone()))
    }
    fn keep_left(&self, keys: &[String]) -> Result<(), String> {
        *self.keys.lock().unwrap() = Some(keys.to_vec());
        self.kept.lock().unwrap().push(keys.to_vec());
        Ok(())
    }
}

type Shared = Arc<Counting>;

/// A start of Hersir on the two services' stores (`hersir`, `gizai`), which outlive it.
fn start(store: &Shared, old: &Shared) -> OneItem<Shared, Shared> {
    OneItem::new(store.clone(), old.clone())
}

fn start_moving(store: &Shared, old: &Shared, left: &Arc<Left>) -> OneItem<Shared, Shared> {
    start(store, old).moving(left.clone())
}

#[test]
fn the_one_item_is_the_account_secrets_under_the_service_hersir() {
    assert_eq!(secrets::SERVICE, "hersir");
    assert_eq!(ITEM, "secrets");
    assert_eq!(SAID_NO, "Hersir can't read its secrets: the keychain said no. Allow Hersir in the keychain prompt to use them.");
}

#[test]
fn eight_threads_with_a_hundred_gets_of_three_keys_at_start_read_the_keychain_once() {
    let (store, old) = (Shared::default(), Shared::default());
    store.inner.set(ITEM, r#"{"cloud/a1/token":"t","cloud/a1/key":"k","bitbucket/login":"b"}"#).unwrap();
    // the first read takes a while, as a prompt does, so the other threads come while it runs
    *store.slow.lock().unwrap() = Duration::from_millis(200);
    let k = Arc::new(start(&store, &old));
    let go = Arc::new(Barrier::new(8));
    let threads: Vec<_> = (0..8).map(|_| {
        let (k, go) = (k.clone(), go.clone());
        thread::spawn(move || {
            go.wait();
            for i in 0..100 {
                let (key, want) = [("cloud/a1/token", "t"), ("cloud/a1/key", "k"), ("bitbucket/login", "b")][i % 3];
                assert_eq!(k.get(key).unwrap().as_deref(), Some(want));
            }
        })
    }).collect();
    for t in threads {
        t.join().unwrap();
    }
    assert_eq!(store.gets(ITEM), 1, "the one item is read once, by one thread");
    assert_eq!(store.all_gets(), 1, "no key is read on its own");
    assert_eq!(old.all_gets(), 0, "gizai isn't asked");
    assert_eq!(store.sets(ITEM), 0, "reading writes nothing");
}

#[test]
fn nothing_asks_the_keychain_before_the_first_secret_is_wanted() {
    let (store, old) = (Shared::default(), Shared::default());
    let left = Left::knowing(&["bitbucket/login"]);
    let k = start_moving(&store, &old, &left);
    assert!(!k.said_no());
    assert!(!format!("{k:?}").is_empty());
    assert_eq!(store.all_gets() + old.all_gets(), 0);
    assert_eq!(left.now(), None, "the move hasn't run");
}

#[test]
fn the_old_items_under_hersir_and_gizai_move_into_the_one_item_once_and_stay() {
    let (store, old) = (Shared::default(), Shared::default());
    // 0.17.0 up to HT-127: each key an item of its own under hersir; before 0.17.0 under gizai
    store.inner.set("cloud/a1/token", "token-hersir").unwrap();
    store.inner.set("cloud/a1/key", "key-hersir").unwrap();
    old.inner.set("cloud/a1/key", "key-gizai").unwrap();
    old.inner.set("bitbucket/login", "login-gizai").unwrap();
    let left = Left::knowing(&["cloud/a1/token", "cloud/a1/key", "cloud/a1/device", "bitbucket/login"]);

    let k = start_moving(&store, &old, &left);
    assert_eq!(k.get("cloud/a1/token").unwrap().as_deref(), Some("token-hersir"));
    assert_eq!(k.get("cloud/a1/key").unwrap().as_deref(), Some("key-hersir"), "hersir's wins over gizai's");
    assert_eq!(k.get("bitbucket/login").unwrap().as_deref(), Some("login-gizai"), "found under gizai");
    assert_eq!(k.get("cloud/a1/device").unwrap(), None, "in neither: nothing, and done");

    let want: BTreeMap<String, String> = [("cloud/a1/token", "token-hersir"), ("cloud/a1/key", "key-hersir"), ("bitbucket/login", "login-gizai")]
        .into_iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    assert_eq!(store.item(), want, "the one item holds them");
    assert_eq!(store.sets(ITEM), 1, "written once");
    assert_eq!(left.now(), Some(vec![]), "the move is done");

    // the old items stay as they were, for an older Hersir after a downgrade; nothing is deleted
    assert_eq!(store.inner.get("cloud/a1/token").unwrap().as_deref(), Some("token-hersir"));
    assert_eq!(store.inner.get("cloud/a1/key").unwrap().as_deref(), Some("key-hersir"));
    assert_eq!(old.inner.get("cloud/a1/key").unwrap().as_deref(), Some("key-gizai"));
    assert_eq!(old.inner.get("bitbucket/login").unwrap().as_deref(), Some("login-gizai"));
    assert_eq!(store.all_deletes() + old.all_deletes(), 0);

    // the next start: the move doesn't run again, only the one item is read
    let (before_store, before_old) = (store.all_gets(), old.all_gets());
    let k2 = start_moving(&store, &old, &left);
    assert_eq!(k2.get("bitbucket/login").unwrap().as_deref(), Some("login-gizai"));
    assert_eq!(store.all_gets() - before_store, 1, "one read: the one item");
    assert_eq!(store.gets(ITEM), 2);
    assert_eq!(old.all_gets(), before_old, "gizai isn't asked again");
    assert_eq!(store.sets(ITEM), 1, "nothing written again");
}

#[test]
fn a_key_that_fails_to_read_stays_where_it_is_and_moves_at_the_next_start() {
    let (store, old) = (Shared::default(), Shared::default());
    store.inner.set("cloud/a1/token", "token").unwrap();
    store.inner.set("bitbucket/login", "login").unwrap();
    store.fail("bitbucket/login", true);
    let left = Left::knowing(&["cloud/a1/token", "bitbucket/login"]);

    let k = start_moving(&store, &old, &left);
    assert_eq!(k.get("cloud/a1/token").unwrap().as_deref(), Some("token"));
    assert_eq!(k.get("bitbucket/login").unwrap(), None, "not moved yet");
    assert!(!k.said_no(), "another error isn't a no");
    assert_eq!(left.now(), Some(vec!["bitbucket/login".to_string()]), "left for the next start");
    assert_eq!(store.inner.get("bitbucket/login").unwrap().as_deref(), Some("login"), "nothing lost");
    assert!(!store.item().contains_key("bitbucket/login"));

    // the next start, with the keychain unlocked: it moves, and the move is done
    store.fail("bitbucket/login", false);
    let k2 = start_moving(&store, &old, &left);
    assert_eq!(k2.get("bitbucket/login").unwrap().as_deref(), Some("login"));
    assert_eq!(k2.get("cloud/a1/token").unwrap().as_deref(), Some("token"));
    assert_eq!(store.gets("cloud/a1/token"), 1, "a key moved once isn't read again");
    assert_eq!(left.now(), Some(vec![]));
    assert_eq!(store.item().get("bitbucket/login").map(String::as_str), Some("login"));
    assert_eq!(store.inner.get("bitbucket/login").unwrap().as_deref(), Some("login"), "the old item stays");
}

#[test]
fn a_secret_saved_before_the_move_ran_wins_over_its_old_item() {
    let (store, old) = (Shared::default(), Shared::default());
    store.inner.set(ITEM, r#"{"bitbucket/login":"new"}"#).unwrap();
    store.inner.set("bitbucket/login", "old").unwrap();
    let left = Left::knowing(&["bitbucket/login"]);
    let k = start_moving(&store, &old, &left);
    assert_eq!(k.get("bitbucket/login").unwrap().as_deref(), Some("new"));
    assert_eq!(store.gets("bitbucket/login"), 0, "not asked: the one item has it");
    assert_eq!(left.now(), Some(vec![]));
}

#[test]
fn a_denied_read_asks_once_and_every_later_get_says_no_without_asking_until_try_again() {
    let (store, old) = (Shared::default(), Shared::default());
    store.inner.set(ITEM, r#"{"cloud/a1/token":"t"}"#).unwrap();
    store.deny(ITEM, true);
    let k = Arc::new(start(&store, &old));

    assert_eq!(k.get("cloud/a1/token").unwrap_err(), SAID_NO);
    assert!(k.said_no());
    // many gets, from many threads, and sets and deletes: none asks
    let threads: Vec<_> = (0..8).map(|_| {
        let k = k.clone();
        thread::spawn(move || {
            for _ in 0..100 {
                assert_eq!(k.get("cloud/a1/token").unwrap_err(), SAID_NO);
            }
        })
    }).collect();
    for t in threads {
        t.join().unwrap();
    }
    assert_eq!(k.set("bitbucket/login", "x").unwrap_err(), SAID_NO);
    assert_eq!(k.delete("cloud/a1/token").unwrap_err(), SAID_NO);
    assert_eq!(store.gets(ITEM), 1, "the keychain was asked once");
    assert_eq!(store.all_gets(), 1);
    assert_eq!(store.sets(ITEM), 0);

    // Try again asks once more; still no
    assert_eq!(k.try_again().unwrap_err(), SAID_NO);
    assert_eq!(store.gets(ITEM), 2);
    assert!(k.said_no());
    assert_eq!(k.get("cloud/a1/token").unwrap_err(), SAID_NO);
    assert_eq!(store.gets(ITEM), 2, "and no more after that");

    // Try again after Allow: once more, and then from memory
    store.deny(ITEM, false);
    k.try_again().unwrap();
    assert!(!k.said_no());
    assert_eq!(store.gets(ITEM), 3);
    assert_eq!(k.get("cloud/a1/token").unwrap().as_deref(), Some("t"));
    assert_eq!(store.gets(ITEM), 3);
}

#[test]
fn try_again_when_the_keychain_didnt_say_no_reads_nothing_more() {
    let (store, old) = (Shared::default(), Shared::default());
    store.inner.set(ITEM, r#"{"k":"v"}"#).unwrap();
    let k = start(&store, &old);
    assert_eq!(k.get("k").unwrap().as_deref(), Some("v"));
    k.try_again().unwrap();
    assert_eq!(store.gets(ITEM), 1);
}

#[test]
fn a_no_to_an_old_item_during_the_move_stops_the_asking_and_leaves_the_rest_to_move() {
    let (store, old) = (Shared::default(), Shared::default());
    store.inner.set("cloud/a1/token", "t").unwrap();
    store.inner.set("cloud/a1/key", "k").unwrap();
    store.inner.set("bitbucket/login", "b").unwrap();
    store.deny("cloud/a1/token", true);
    let left = Left::knowing(&["cloud/a1/token", "cloud/a1/key", "bitbucket/login"]);
    let k = start_moving(&store, &old, &left);

    assert_eq!(k.get("cloud/a1/key").unwrap_err(), SAID_NO);
    assert!(k.said_no());
    assert_eq!(store.gets("cloud/a1/key") + store.gets("bitbucket/login"), 0, "nothing asked after the no");
    assert_eq!(old.all_gets(), 0);
    let mut now = left.now().expect("kept");
    now.sort();
    assert_eq!(now, vec!["bitbucket/login", "cloud/a1/key", "cloud/a1/token"], "all three move later");
    assert_eq!(store.sets(ITEM), 0);
    assert_eq!(store.inner.get("cloud/a1/token").unwrap().as_deref(), Some("t"), "nothing lost");

    // Try again after Allow moves them all
    store.deny("cloud/a1/token", false);
    k.try_again().unwrap();
    assert_eq!(k.get("cloud/a1/token").unwrap().as_deref(), Some("t"));
    assert_eq!(k.get("cloud/a1/key").unwrap().as_deref(), Some("k"));
    assert_eq!(k.get("bitbucket/login").unwrap().as_deref(), Some("b"));
    assert_eq!(left.now(), Some(vec![]));
}

#[test]
fn a_no_when_saving_stops_the_asking_too() {
    let (store, old) = (Shared::default(), Shared::default());
    let k = start(&store, &old);
    assert_eq!(k.get("k").unwrap(), None);
    store.deny(ITEM, true);
    assert_eq!(k.set("k", "v").unwrap_err(), SAID_NO);
    assert!(k.said_no());
    assert_eq!(k.get("k").unwrap_err(), SAID_NO);
    assert_eq!(store.gets(ITEM), 1);
    assert_eq!(store.sets(ITEM), 1);
}

#[test]
fn another_error_isnt_kept_and_the_next_get_asks_again() {
    let (store, old) = (Shared::default(), Shared::default());
    store.inner.set(ITEM, r#"{"k":"v"}"#).unwrap();
    store.fail(ITEM, true);
    let k = start(&store, &old);
    let e = k.get("k").unwrap_err();
    assert_ne!(e, SAID_NO);
    assert!(e.contains("locked"), "{e}");
    assert!(!k.said_no());
    store.fail(ITEM, false);
    assert_eq!(k.get("k").unwrap().as_deref(), Some("v"));
    assert_eq!(store.gets(ITEM), 2);
}

#[test]
fn set_delete_and_get_after_a_restart_give_the_right_values() {
    let (store, old) = (Shared::default(), Shared::default());
    let k = start(&store, &old);
    k.set("cloud/a1/token", "t1").unwrap();
    k.set("cloud/a1/key", "k1").unwrap();
    k.set("bitbucket/login", "b1").unwrap();
    k.set("cloud/a1/token", "t2").unwrap();
    k.delete("cloud/a1/key").unwrap();
    k.delete("never/there").unwrap();
    assert_eq!(store.gets(ITEM), 1, "read once, then memory");
    assert_eq!(store.sets(ITEM), 5, "each change writes the whole item once; deleting what isn't there writes nothing");
    // the same value again writes nothing
    k.set("bitbucket/login", "b1").unwrap();
    assert_eq!(store.sets(ITEM), 5);
    // only the one item: no per-key items are written or deleted
    assert_eq!(store.inner.get("cloud/a1/token").unwrap(), None);
    assert_eq!(store.all_deletes(), 0);

    // a new process on the same keychain
    let k2 = start(&store, &old);
    assert_eq!(k2.get("cloud/a1/token").unwrap().as_deref(), Some("t2"));
    assert_eq!(k2.get("cloud/a1/key").unwrap(), None);
    assert_eq!(k2.get("bitbucket/login").unwrap().as_deref(), Some("b1"));
    assert_eq!(store.gets(ITEM), 2);
}

#[test]
fn a_key_saved_or_deleted_before_its_old_item_could_move_no_longer_moves_over_it() {
    let (store, old) = (Shared::default(), Shared::default());
    store.inner.set("bitbucket/login", "old-login").unwrap();
    store.fail("bitbucket/login", true);
    let left = Left::knowing(&["bitbucket/login"]);
    let k = start_moving(&store, &old, &left);
    assert_eq!(k.get("bitbucket/login").unwrap(), None);
    assert_eq!(left.now(), Some(vec!["bitbucket/login".to_string()]));
    // you sign in again here: the new login wins, and the old item no longer moves in
    k.set("bitbucket/login", "new-login").unwrap();
    assert_eq!(left.now(), Some(vec![]));
    store.fail("bitbucket/login", false);
    let k2 = start_moving(&store, &old, &left);
    assert_eq!(k2.get("bitbucket/login").unwrap().as_deref(), Some("new-login"));
}

#[test]
fn a_one_item_that_isnt_json_is_an_error_without_its_text() {
    let (store, old) = (Shared::default(), Shared::default());
    store.inner.set(ITEM, "not json sekrit").unwrap();
    let k = start(&store, &old);
    let e = k.get("k").unwrap_err();
    assert!(!e.contains("sekrit"), "{e}");
    assert!(e.contains("secrets"), "{e}");
}

#[test]
fn its_debug_never_shows_a_value() {
    let (store, old) = (Shared::default(), Shared::default());
    let k = start(&store, &old);
    k.set("cloud/a1/token", "very-secret-value").unwrap();
    let d = format!("{k:?}");
    assert!(!d.contains("very-secret-value"), "{d}");
}
