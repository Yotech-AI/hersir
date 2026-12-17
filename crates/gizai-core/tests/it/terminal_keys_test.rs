// HT-3 QA: the terminal app of 0.23.0 and 0.24.0 signed in with a lasting token (the scope {"client":"terminal"}). Hersir
// has no terminal app any more, so `tokens::delete_terminal_keys` deletes those tokens, valid and revoked, and the setting
// `terminal_key_used`, once per database. Every other token and setting stays. Neither that setting nor the mark is one of
// this computer's own, so a restored snapshot of those versions is cleaned at the start after it.
use gizai_core::db::Db;
use gizai_core::{ids, scope, seed, settings, tokens};
use serde_json::{Value, json};

const HOUR: i64 = 60 * 60 * 1000;

fn terminal() -> Value {
    json!({"client": "terminal"})
}

fn desktop() -> Value {
    json!({"client": "claude-desktop"})
}

/// A database with a person in it: the person's id.
fn opened() -> (Db, String) {
    let db = Db::open_in_memory().unwrap();
    let you = seed::ensure_seed(&db, "Jeffrey").unwrap().you_id;
    (db, you)
}

/// The scopes of the tokens there are, revoked ones too, in order.
fn scopes(db: &Db) -> Vec<String> {
    db.read(|c| {
        let mut q = c.prepare("SELECT scopes_json FROM api_tokens ORDER BY scopes_json, rowid")?;
        Ok(q.query_map([], |r| r.get(0))?.collect::<Result<Vec<String>, _>>()?)
    }).unwrap()
}

fn mark(db: &Db) -> Option<Value> {
    settings::get(db, "terminal_keys_deleted").unwrap()
}

#[test]
fn the_terminal_apps_keys_go_valid_and_revoked_with_when_it_was_used_and_every_other_token_stays() {
    let (db, you) = opened();
    let replaced = tokens::mint_lasting(&db, &you, terminal()).unwrap();
    let key = tokens::mint_lasting(&db, &you, terminal()).unwrap();
    assert!(tokens::verify(&db, &replaced).unwrap().is_none() && tokens::verify(&db, &key).unwrap().is_some(), "one valid, one revoked");
    let claude = tokens::mint_lasting(&db, &you, desktop()).unwrap();
    // a chat's, also one whose text has the word, and a client whose name only starts with it
    let chat = tokens::mint(&db, &you, json!({"chat": "terminal"}), HOUR).unwrap();
    let wider = tokens::mint(&db, &you, json!({"client": "terminal", "chat": "T1"}), HOUR).unwrap();
    let other = tokens::mint_lasting(&db, &you, json!({"client": "terminal-2"})).unwrap();
    settings::set(&db, "terminal_key_used", &json!({"fingerprint": "3f9a1c0e5b7d2a64", "at": 1})).unwrap();
    settings::set(&db, "claude_bin", &"claude").unwrap();
    let before = ids::now_ms();

    assert_eq!(tokens::delete_terminal_keys(&db).unwrap(), 2, "both rows, not only the valid one");
    assert_eq!(scopes(&db).iter().filter(|s| **s == terminal().to_string()).count(), 0, "deleted, not revoked: {:?}", scopes(&db));
    assert!(tokens::verify(&db, &key).unwrap().is_none());
    for (what, t) in [("Claude Desktop's", &claude), ("a chat's", &chat), ("one with more in its scope", &wider), ("another client's", &other)] {
        assert!(tokens::verify(&db, t).unwrap().is_some(), "{what} token stays valid");
    }
    assert_eq!(settings::get::<Value>(&db, "terminal_key_used").unwrap(), None);
    assert_eq!(settings::get::<String>(&db, "claude_bin").unwrap().as_deref(), Some("claude"));
    let m = mark(&db).expect("marked");
    assert_eq!(m["deleted"], 2, "{m}");
    assert!(m["at"].as_i64().is_some_and(|at| at >= before && at <= ids::now_ms()), "{m}");
}

#[test]
fn it_runs_once_so_a_token_added_later_stays_and_the_mark_keeps_its_first_time() {
    let (db, you) = opened();
    // a Hersir that never had a terminal app: nothing to delete, and marked all the same
    assert_eq!(tokens::delete_terminal_keys(&db).unwrap(), 0);
    let first = mark(&db).expect("marked");
    assert_eq!(first["deleted"], 0, "{first}");
    let later = tokens::mint_lasting(&db, &you, terminal()).unwrap();
    settings::set(&db, "terminal_key_used", &json!({"fingerprint": "x", "at": 2})).unwrap();
    assert_eq!(tokens::delete_terminal_keys(&db).unwrap(), 0);
    assert!(tokens::verify(&db, &later).unwrap().is_some(), "once: a later row isn't looked for");
    assert!(settings::get::<Value>(&db, "terminal_key_used").unwrap().is_some());
    assert_eq!(mark(&db).unwrap(), first);
}

#[test]
fn neither_the_mark_nor_the_keys_last_use_is_this_computers_own_so_a_restored_snapshot_is_cleaned_too() {
    for key in ["terminal_keys_deleted", "terminal_key_used"] {
        assert!(!scope::this_computer(key), "{key}: today's value would go over the snapshot's, or stay after it");
    }
}
