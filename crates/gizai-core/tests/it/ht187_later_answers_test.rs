// HT-187 QA: what a chat's Claude Code that stays for a background job needs of the database: its token is valid for longer
// (`tokens::extend`), and an answer that ended before its result line came gets what it cost when that line comes
// (`runs::correct_chat`), without any other change to its run.
use gizai_core::db::Db;
use gizai_core::model::AgentInput;
use gizai_core::{chat, ids, runs, seed, team, tokens};
use serde_json::json;

const HOUR: i64 = 60 * 60 * 1000;

#[test]
fn a_valid_token_gets_more_time_never_less_and_an_expired_revoked_or_lasting_one_stays_as_it_is() {
    let db = Db::open_in_memory().unwrap();
    let you = seed::ensure_seed(&db, "Jeffrey").unwrap().you_id;
    let expires = |t: &str| db.read(|c| Ok(c.query_row("SELECT expires_at FROM api_tokens WHERE token_sha256=?1", [tokens::sha256_hex(t)],
                                                       |r| r.get::<_, Option<i64>>(0))?)).unwrap();
    let token = tokens::mint(&db, &you, json!({"run": "r1"}), HOUR).unwrap();
    tokens::extend(&db, &token, 5 * HOUR).unwrap();
    let longer = expires(&token).unwrap();
    assert!(longer > ids::now_ms() + 4 * HOUR, "five hours from now");
    tokens::extend(&db, &token, HOUR).unwrap();
    assert_eq!(expires(&token), Some(longer), "never shorter");
    assert!(tokens::verify(&db, &token).unwrap().is_some());

    let old = tokens::mint(&db, &you, json!({"run": "r2"}), -1).unwrap();
    tokens::extend(&db, &old, HOUR).unwrap();
    assert!(tokens::verify(&db, &old).unwrap().is_none(), "an expired one stays so");
    let gone = tokens::mint(&db, &you, json!({"run": "r3"}), HOUR).unwrap();
    tokens::revoke(&db, &gone).unwrap();
    tokens::extend(&db, &gone, HOUR).unwrap();
    assert!(tokens::verify(&db, &gone).unwrap().is_none(), "and a revoked one");
    let lasting = tokens::mint_lasting(&db, &you, json!({"client": "x"})).unwrap();
    tokens::extend(&db, &lasting, HOUR).unwrap();
    assert_eq!(expires(&lasting), None, "a lasting one still has no end");
}

#[test]
fn what_an_ended_chat_answer_cost_is_put_right_and_only_that() {
    let db = Db::open_in_memory().unwrap();
    let you = seed::ensure_seed(&db, "Jeffrey").unwrap().you_id;
    let team_id = team::list(&db).unwrap()[0].id.clone();
    let chief = team::add_agent(&db, &you, &team_id, AgentInput { name: "Chief".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    let thread = chat::create_thread(&db, &you, &chief, "Chat").unwrap();
    let run = runs::create_chat_on(&db, &chief, &thread, None, "S", "/x", "/x/log").unwrap();
    assert!(runs::correct_chat(&db, &run, 1, 1, 1).is_err(), "not while it runs");
    runs::finish_chat(&db, &run, "succeeded", 0, 900, 90, None).unwrap();
    let before = runs::get(&db, &run).unwrap();
    runs::correct_chat(&db, &run, 10_000, 1000, 100).unwrap();
    let after = runs::get(&db, &run).unwrap();
    assert_eq!((after.cost_usd_micros, after.input_tokens, after.output_tokens), (10_000, 1000, 100));
    assert_eq!((after.status, after.ended_at, after.error), (before.status, before.ended_at, before.error));
}
