//! HT-3 QA: Hersir's socket serves its own tools (MCP) and no client API, and the key the terminal app of 0.23.0 and 0.24.0
//! signed in with goes from the database at the first start without that app.
//!
//! - The first start deletes the rows of `api_tokens` with the scope `{"client":"terminal"}`, valid and revoked, and the
//!   setting that said when the key was used. It does so once: a row added later stays. Claude Desktop's token and a
//!   chat's work on.
//! - A restored snapshot of 0.24.0 brings its key back: the start after the restore deletes it.
//! - On the socket (the named pipe on Windows) a hello of the terminal app, with its old key and `"protocol":
//!   "hersir-client/1"`, gets the refusal any token gets that isn't valid, and the connection closes. Beside it a chat's
//!   key and Claude Desktop's get Hersir's tools, and the client API's methods (`call`, `watch`, `attach`) are unknown there.
#[path = "../support/data_lock.rs"]
mod data_lock;
use std::path::Path;
use std::time::{Duration, Instant};

use gizai_core::backups::Reason;
use gizai_core::model::AgentInput;
use gizai_core::{settings, team, tokens};
use gizai_lib::{AppState, backups, mcp, restore};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};

/// What the client API's contract (C1) had as the protocol in a client's hello.
const PROTOCOL: &str = "hersir-client/1";
const MARK: &str = "terminal_keys_deleted";
const USED: &str = "terminal_key_used";

fn terminal() -> Value {
    json!({"client": "terminal"})
}

/// The rows of `api_tokens` with the terminal key's scope: (all, of which revoked).
fn terminal_rows(st: &AppState) -> (i64, i64) {
    st.db.read(|c| Ok(c.query_row("SELECT count(*), count(revoked_at) FROM api_tokens WHERE scopes_json = ?1", [terminal().to_string()],
                                  |r| Ok((r.get(0)?, r.get(1)?)))?)).unwrap()
}

fn setting(st: &AppState, key: &str) -> Option<Value> {
    settings::get(&st.db, key).unwrap()
}

struct Keys {
    terminal: String,
    desktop: String,
    chat: String,
}

/// Makes the data of `st` as 0.24.0 left it: no mark, a terminal key and the one it replaced, when it was last used, and
/// beside them Claude Desktop's token and a chat's.
fn as_0_24_0(st: &AppState) -> Keys {
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let lead = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput { name: "Team Lead".into(), role_key: "lead".into(),
        chat_enabled: Some(true), ..Default::default() }).unwrap();
    st.db.write(None, |w| Ok(w.conn().execute("DELETE FROM settings WHERE key = ?1", [MARK])?)).unwrap();
    tokens::mint_lasting(&st.db, &st.you_id, terminal()).unwrap();
    let terminal = tokens::mint_lasting(&st.db, &st.you_id, terminal()).unwrap();
    settings::set(&st.db, USED, &json!({"fingerprint": &tokens::sha256_hex(&terminal)[..16], "at": 1})).unwrap();
    let desktop = tokens::mint_lasting(&st.db, &st.you_id, gizai_lib::claude_desktop::scope()).unwrap();
    let chat = tokens::mint(&st.db, &lead, json!({"chat": "T"}), 60 * 60_000).unwrap();
    assert_eq!(terminal_rows(st), (2, 1), "one valid, one revoked");
    Keys { terminal, desktop, chat }
}

/// Hersir quits and starts again on the same data.
fn restarted(st: AppState, dir: &Path) -> AppState {
    let data = st.data_dir.clone();
    drop(st);
    data_lock::released_blocking(&data);
    gizai_lib::test_state(dir)
}

#[test]
fn the_first_start_without_the_terminal_app_deletes_its_key_once_and_keeps_every_other_token() {
    let dir = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(dir.path());
    assert_eq!(setting(&st, MARK).map(|m| m["deleted"].clone()), Some(json!(0)), "new data is marked at its first start");
    let keys = as_0_24_0(&st);

    let st = restarted(st, dir.path());
    assert_eq!(terminal_rows(&st), (0, 0), "both rows are deleted");
    assert_eq!(setting(&st, USED), None);
    let mark = setting(&st, MARK).expect("marked");
    assert_eq!(mark["deleted"], 2, "{mark}");
    assert!(tokens::verify(&st.db, &keys.terminal).unwrap().is_none());
    assert!(tokens::verify(&st.db, &keys.desktop).unwrap().is_some(), "Claude Desktop stays connected");
    assert!(gizai_lib::claude_desktop::status(&st).unwrap().connected, "and Settings says so");
    assert!(tokens::verify(&st.db, &keys.chat).unwrap().is_some());

    // once: what comes later isn't looked for, and the mark stays as it was
    tokens::mint_lasting(&st.db, &st.you_id, terminal()).unwrap();
    let st = restarted(st, dir.path());
    assert_eq!(terminal_rows(&st), (1, 0), "a row added later stays");
    assert_eq!(setting(&st, MARK), Some(mark));
}

#[test]
fn a_restored_snapshot_of_0_24_0_loses_its_key_at_the_start_after_the_restore() {
    let dir = tempfile::tempdir().unwrap();
    let usb = dir.path().join("usb");
    std::fs::create_dir_all(&usb).unwrap();
    let st = gizai_lib::test_state(dir.path());
    let keys = as_0_24_0(&st);
    let snapshot = backups::back_up(&st, Some(&usb), Reason::Manual).unwrap().manifest.name;
    // this Hersir deleted its own since
    let st = restarted(st, dir.path());
    assert_eq!(terminal_rows(&st), (0, 0));
    let mark = setting(&st, MARK).expect("marked");

    restore::start(&st, &usb.to_string_lossy(), &snapshot).unwrap();
    let end = Instant::now() + Duration::from_secs(60);
    let done = loop {
        let s = restore::status(&st);
        if matches!(s.state.as_str(), "ready" | "failed" | "none") {
            break s;
        }
        assert!(Instant::now() < end, "timed out: {s:?}");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(done.state, "ready", "{done:?}");
    let st = restarted(st, dir.path());
    assert!(restore::status(&st).result.is_some_and(|r| r.ok), "this start has the snapshot's data");
    // the snapshot had two rows and no mark: this start looked again
    assert_eq!(terminal_rows(&st), (0, 0));
    assert_eq!(setting(&st, USED), None);
    let again = setting(&st, MARK).expect("marked");
    assert_eq!(again["deleted"], 2, "{again}");
    assert!(again["at"].as_i64() > mark["at"].as_i64(), "{again} after {mark}");
    assert!(tokens::verify(&st.db, &keys.desktop).unwrap().is_some(), "the snapshot's Claude Desktop token is there");
}

// ---- the socket ----

type Rd = Box<dyn AsyncRead + Send + Unpin>;
type Wr = Box<dyn AsyncWrite + Send + Unpin>;

#[cfg(unix)]
async fn open(path: &Path) -> (Rd, Wr) {
    let (r, w) = tokio::io::split(tokio::net::UnixStream::connect(path).await.unwrap());
    (Box::new(r), Box::new(w))
}

#[cfg(windows)]
async fn open(path: &Path) -> (Rd, Wr) {
    // the one free pipe may be taken for a moment, until Hersir makes the next
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        match tokio::net::windows::named_pipe::ClientOptions::new().open(path) {
            Ok(s) => {
                let (r, w) = tokio::io::split(s);
                return (Box::new(r), Box::new(w));
            }
            Err(e) => assert!(Instant::now() < end, "{e}"),
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Sends `hello` and then `requests`, and reads up to `expect` answers; whether the connection closed after fewer.
async fn session(st: &AppState, hello: &Value, requests: &[Value], expect: usize) -> (Vec<Value>, bool) {
    let (r, mut w) = open(&st.mcp_socket).await;
    for line in std::iter::once(hello).chain(requests) {
        // a refused hello is answered and closed at once, so a later line may meet a closed socket
        let _ = w.write_all(format!("{line}\n").as_bytes()).await;
    }
    let _ = w.flush().await;
    let mut lines = BufReader::new(r).lines();
    let mut out = vec![];
    while out.len() < expect {
        match tokio::time::timeout(Duration::from_secs(10), lines.next_line()).await {
            Ok(Ok(Some(l))) => out.push(serde_json::from_str(&l).unwrap_or_else(|e| panic!("not JSON: {l:?} ({e})"))),
            Ok(_) => return (out, true),
            Err(_) => panic!("Hersir neither answered nor closed in 10 s: {out:?}"),
        }
    }
    (out, false)
}

fn ask(id: i64, method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
}

#[test]
fn a_hello_of_the_terminal_app_is_refused_as_any_token_that_isnt_valid_and_the_tools_work_beside_it() {
    let dir = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(dir.path());
    let keys = as_0_24_0(&st);
    let st = restarted(st, dir.path());
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    rt.block_on(async {
        let server = mcp::start(&st).unwrap();
        let ping = ask(1, "ping", json!({}));
        for hello in [json!({"token": keys.terminal, "protocol": PROTOCOL, "app": "hersir-tui 0.24.0"}), json!({"token": keys.terminal})] {
            let (out, closed) = session(&st, &hello, std::slice::from_ref(&ping), 2).await;
            assert_eq!(out.len(), 1, "one answer, the refusal: {out:?}");
            assert!(closed, "and the connection closes");
            assert_eq!(out[0]["error"], "this token is not valid: the chat turn has ended or it was never issued", "{out:?}");
            assert!(out[0].get("min_client").is_none() && out[0].get("version").is_none(), "no welcome of the client API: {out:?}");
        }
        // a chat's key and Claude Desktop's: Hersir's tools
        for (who, token) in [("a chat", &keys.chat), ("Claude Desktop", &keys.desktop)] {
            let hello = json!({"token": token});
            let requests = [ask(1, "initialize", json!({"protocolVersion": "2025-06-18"})), json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
                            ask(2, "tools/list", json!({}))];
            let (out, _) = session(&st, &hello, &requests, 2).await;
            assert_eq!(out.len(), 2, "{who}: {out:?}");
            assert_eq!(out[0]["result"]["serverInfo"]["name"], "hersir", "{who}");
            assert!(out[1]["result"]["tools"].as_array().is_some_and(|t| t.len() > 5), "{who}: {}", out[1]);
            // the client API's methods are no methods here, whatever protocol the hello names
            let hello = json!({"token": token, "protocol": PROTOCOL});
            let requests = [ask(1, "call", json!({"cmd": "list_tasks", "args": {"filter": {}}})), ask(2, "watch", json!({"events": ["rows-changed"]})),
                            ask(3, "attach", json!({"id": "x"}))];
            let (out, _) = session(&st, &hello, &requests, 3).await;
            assert_eq!(out.len(), 3, "{who}: {out:?}");
            for (a, q) in out.iter().zip(&requests) {
                assert_eq!((&a["id"], &a["error"]["code"]), (&q["id"], &json!(-32601)), "{who}, {}: {a}", q["method"]);
            }
        }
        server.abort();
    });
    rt.shutdown_timeout(Duration::from_secs(5));
}
