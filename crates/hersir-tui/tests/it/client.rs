//! The client of Hersir's client API (contract C1), against the fake Hersir: the hello and each answer to it, `call` with
//! the window's arguments and Hersir's refusals, many calls at once, a call without an answer, `watch` and its events,
//! `attach` and `detach`, and a dropped connection.
use crate::fake::{ALL_EVENTS, FakeHersir, Folder, HOST, Hello, KEY, NOT_THE_KEY, VERSION, YOU};
use crate::support::NOW;
use hersir_tui::client::{self, CallError, Client, HelloError, Note, Welcome};
use hersir_tui::demo::DemoSource;
use hersir_tui::source::Source;
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

const SECOND: Duration = Duration::from_secs(1);

fn connect(fake: &FakeHersir) -> (Client, Receiver<Note>) {
    let (tx, rx) = mpsc::channel();
    let client = Client::connect(&fake.socket(), KEY, move |note| {
        let _ = tx.send(note);
    })
    .unwrap_or_else(|e| panic!("no welcome: {e}"));
    (client, rx)
}

fn refused(fake: &FakeHersir, key: &str) -> HelloError {
    match Client::connect(&fake.socket(), key, |_| {}) {
        Ok(_) => panic!("Hersir should refuse this hello"),
        Err(e) => e,
    }
}

fn demo(cmd: &str, args: Value) -> Value {
    DemoSource::at(NOW).call(cmd, args).unwrap()
}

#[test]
fn the_hello_names_the_key_the_protocol_and_hersir_tui_and_the_welcome_is_read() {
    let fake = FakeHersir::start();
    let (c, _) = connect(&fake);
    let app = format!("hersir-tui {}", env!("CARGO_PKG_VERSION"));
    assert_eq!(client::app(), app);
    assert_eq!(fake.hellos(), vec![json!({"token": KEY, "protocol": "hersir-client/1", "app": app})]);
    assert_eq!(client::PROTOCOL, "hersir-client/1");
    let want = Welcome { version: VERSION.into(), host: HOST.into(), you_id: YOU.into(), min_client: VERSION.into() };
    assert_eq!(c.welcome, want);
    assert!(c.is_open());
    assert_eq!(connections_once_counted(&fake, 1), 1);
}

/// The fake's open connections once it counted at least `n`: it counts one just after it sent the welcome, so the
/// client can have it a moment before (seen on Windows).
fn connections_once_counted(fake: &FakeHersir, n: usize) -> usize {
    crate::fake::wait_until(SECOND, || fake.connections() >= n);
    fake.connections()
}

#[test]
fn each_hello_hersir_refuses_says_why() {
    let fake = FakeHersir::start();
    let version = env!("CARGO_PKG_VERSION");
    // a key that isn't the terminal key (Hersir made a new one): Hersir's sentence
    let e = refused(&fake, "an older key");
    assert_eq!(e, HelloError::Refused(NOT_THE_KEY.into()));
    assert_eq!(e.to_string(), NOT_THE_KEY);
    // a Hersir that serves only newer hersir-tui (its welcome's min_client)
    fake.set_hello(Hello::Welcome { version: "99.1.0".into(), min_client: "99.0.0".into() });
    let e = refused(&fake, KEY);
    assert_eq!(e, HelloError::TooOld { hersir: "99.1.0".into() });
    assert_eq!(e.to_string(), format!("Update Hersir: hersir-tui {version} is older than Hersir 99.1.0 serves."));
    // …or that refuses the hello for it, as Hersir does
    fake.set_hello(Hello::Refuse("Update hersir-tui: Hersir 0.23.0 works with hersir-tui 0.23.0 and newer.".into()));
    let e = refused(&fake, KEY);
    assert_eq!(e, HelloError::TooOld { hersir: "0.23.0".into() });
    assert_eq!(e.to_string(), format!("Update Hersir: hersir-tui {version} is older than Hersir 0.23.0 serves."));
    // a Hersir from before the client API reads the hello as MCP's
    fake.set_hello(Hello::Mcp);
    let e = refused(&fake, KEY);
    assert_eq!(e, HelloError::NoClientApi);
    assert!(e.to_string().ends_with("has no terminal API yet: update Hersir."), "{e}");
    // a Hersir that ends the connection without answering (it is quitting)
    fake.set_hello(Hello::Close);
    assert!(matches!(refused(&fake, KEY), HelloError::Unreachable(_)));
    // an older or equal min_client is welcome; none of the refused ones stayed open
    fake.set_hello(Hello::Welcome { version: "0.30.0".into(), min_client: "0.1.0".into() });
    let (c, _) = connect(&fake);
    assert_eq!(c.welcome.version, "0.30.0");
    fake.set_hello(Hello::Welcome { version: "0.30.0".into(), min_client: version.into() });
    let (_c2, _) = connect(&fake);
    assert_eq!(connections_once_counted(&fake, 2), 2);
}

#[test]
fn nothing_on_the_socket_is_unreachable_until_hersir_listens() {
    let folder = Folder::new("none");
    let socket = gizai_mcp::socket_path(&folder.0);
    assert!(!client::answers(&socket));
    assert!(matches!(Client::connect(&socket, KEY, |_| {}), Err(HelloError::Unreachable(_))));
    let mut fake = FakeHersir::at(&folder.0);
    fake.listen();
    assert!(client::answers(&socket));
    // knocking isn't a hello: no connection stays
    assert!(fake.hellos().is_empty());
    fake.quit();
    assert!(!client::answers(&socket));
}

#[test]
fn a_call_answers_as_the_window_gets_it_and_a_refusal_has_hersirs_sentence_and_kind() {
    let fake = FakeHersir::start();
    let (c, _) = connect(&fake);
    assert_eq!(c.call("list_tasks", json!({"filter": {}})).unwrap(), demo("list_tasks", json!({})));
    assert_eq!(c.call("get_team", json!({"id": null})).unwrap(), demo("get_team", json!({"id": null})));
    assert_eq!(c.call("you_id", json!({})).unwrap(), json!(YOU));
    // the window's arguments go as they are (camelCase), in C1's request
    fake.answer("move_task", json!(null));
    let args = json!({"id": "t1", "stateId": "s1", "sortKey": "a0"});
    assert_eq!(c.call("move_task", args.clone()).unwrap(), Value::Null);
    assert_eq!(fake.calls().last().unwrap(), &("move_task".to_string(), args.clone()));
    let requests = fake.requests();
    let last = requests.last().unwrap();
    assert_eq!(last["jsonrpc"], "2.0");
    assert_eq!(last["method"], "call");
    assert_eq!(last["params"], json!({"cmd": "move_task", "args": args}));
    // every request its own id
    let mut ids: Vec<u64> = requests.iter().map(|r| r["id"].as_u64().expect("a number id")).collect();
    let n = ids.len();
    ids.dedup();
    assert_eq!(ids.len(), n, "ids repeat: {requests:?}");
    // a refused call: Hersir's sentence and its kind, and the connection goes on
    for kind in ["unknown", "host_only", "refused", "failed"] {
        let sentence = format!("Hersir refused this ({kind}).");
        fake.refuse("editor_open", &sentence, kind);
        let e = c.call("editor_open", json!({"path": "/x"})).unwrap_err();
        assert_eq!(e, CallError::Hersir { message: sentence.clone(), kind: kind.into() });
        assert_eq!(e.to_string(), sentence);
    }
    assert!(c.is_open());
    // a line that isn't JSON, a method it doesn't know, an answer nobody waits for: nothing changes
    fake.send_raw("not json");
    fake.send_raw(r#"{"jsonrpc":"2.0","method":"something-new","params":{}}"#);
    fake.send_raw(r#"{"jsonrpc":"2.0","id":99999,"result":1}"#);
    assert_eq!(c.call("you_id", json!({})).unwrap(), json!(YOU));
}

#[test]
fn calls_from_many_threads_each_get_their_own_answer() {
    let fake = FakeHersir::start();
    let (c, _) = connect(&fake);
    let c = Arc::new(c);
    fake.delay("get_team", Duration::from_millis(1500));
    let slow = {
        let c = c.clone();
        std::thread::spawn(move || c.call("get_team", json!({"id": null})))
    };
    // the slow call is out first; answers come back in another order
    assert!(crate::fake::wait_until(SECOND, || fake.calls().iter().any(|(cmd, _)| cmd == "get_team")));
    let t = Instant::now();
    assert_eq!(c.call("you_id", json!({})).unwrap(), json!(YOU));
    assert!(t.elapsed() < Duration::from_millis(1000), "a call waited for another's answer: {:?}", t.elapsed());
    assert!(!slow.is_finished());
    assert_eq!(slow.join().unwrap().unwrap(), demo("get_team", json!({"id": null})));
    let many: Vec<_> = (0..8)
        .map(|i| {
            let c = c.clone();
            std::thread::spawn(move || (i, c.call(if i % 2 == 0 { "you_id" } else { "live_runs" }, json!({}))))
        })
        .collect();
    for t in many {
        let (i, answer) = t.join().unwrap();
        let want = if i % 2 == 0 { json!(YOU) } else { demo("live_runs", json!({})) };
        assert_eq!(answer.unwrap(), want);
    }
}

#[test]
fn a_call_without_an_answer_stops_waiting() {
    let fake = FakeHersir::start();
    let (mut c, _) = connect(&fake);
    assert_eq!(client::CALL_WAIT, Duration::from_secs(30));
    let wait = Duration::from_millis(200);
    c.set_wait(wait);
    fake.delay("list_tasks", Duration::from_millis(800));
    let t = Instant::now();
    assert_eq!(c.call("list_tasks", json!({"filter": {}})), Err(CallError::NoAnswer(wait)));
    assert!(t.elapsed() < Duration::from_millis(700), "{:?}", t.elapsed());
    // the late answer finds nobody, and the next call gets its own
    std::thread::sleep(Duration::from_millis(800));
    assert_eq!(c.call("you_id", json!({})).unwrap(), json!(YOU));
    assert!(c.is_open());
}

#[test]
fn watch_asks_for_events_which_come_in_order_and_a_new_watch_replaces_the_list() {
    let fake = FakeHersir::start();
    let (c, notes) = connect(&fake);
    c.watch(&["rows-changed"]).unwrap();
    assert_eq!(fake.watches(), vec![vec!["rows-changed".to_string()]]);
    let watch = fake.requests().into_iter().find(|r| r["method"] == "watch").unwrap();
    assert_eq!(watch["params"], json!({"events": ["rows-changed"]}));
    assert_eq!(fake.emit("runs-changed", json!({})), 0, "not watched");
    assert_eq!(fake.emit("rows-changed", json!({"table": "tasks"})), 1);
    assert_eq!(notes.recv_timeout(SECOND).unwrap(), Note::Event { name: "rows-changed".into(), payload: json!({"table": "tasks"}) });
    c.watch(ALL_EVENTS).unwrap();
    assert_eq!(fake.watches().last().unwrap(), &ALL_EVENTS.iter().map(|e| e.to_string()).collect::<Vec<_>>());
    for (i, name) in ALL_EVENTS.iter().enumerate() {
        assert_eq!(fake.emit(name, json!({"n": i})), 1);
    }
    for (i, name) in ALL_EVENTS.iter().enumerate() {
        assert_eq!(notes.recv_timeout(SECOND).unwrap(), Note::Event { name: name.to_string(), payload: json!({"n": i}) });
    }
    // none stops them
    c.watch(&[]).unwrap();
    assert_eq!(fake.emit("rows-changed", json!({"table": "tasks"})), 0);
    assert!(notes.recv_timeout(Duration::from_millis(200)).is_err());
}

#[test]
fn attach_gives_a_terminals_output_and_detach_ends_it() {
    let fake = FakeHersir::start();
    let (c, notes) = connect(&fake);
    c.attach("term-1").unwrap();
    assert_eq!(notes.recv_timeout(SECOND).unwrap(), Note::Output { id: "term-1".into(), seq: 1, data: "aGVsbG8=".into() });
    c.detach("term-1").unwrap();
    let methods: Vec<(String, Value)> =
        fake.requests().iter().map(|r| (r["method"].as_str().unwrap().to_string(), r["params"].clone())).collect();
    assert_eq!(methods, vec![("attach".into(), json!({"id": "term-1"})), ("detach".into(), json!({"id": "term-1"}))]);
    // input, size and flow control are calls
    fake.answer("terminal_input", json!(null));
    c.call("terminal_input", json!({"id": "term-1", "data": "bHM=", "binary": false})).unwrap();
    assert_eq!(fake.calls().last().unwrap().0, "terminal_input");
}

/// GA-423: another place took an attached terminal: `terminal-taken` comes as `Note::Taken` with the terminal and who
/// took it, in its order with the output; one without an id or `by` is dropped.
#[test]
fn terminal_taken_comes_as_a_note_with_the_terminal_and_who_took_it() {
    let fake = FakeHersir::start();
    let (c, notes) = connect(&fake);
    c.attach("term-1").unwrap();
    assert_eq!(notes.recv_timeout(SECOND).unwrap(), Note::Output { id: "term-1".into(), seq: 1, data: "aGVsbG8=".into() });
    fake.take("term-1", "window");
    assert_eq!(notes.recv_timeout(SECOND).unwrap(), Note::Taken { id: "term-1".into(), by: "window".into() });
    fake.send_raw(r#"{"jsonrpc":"2.0","method":"terminal-taken","params":{"id":"term-1"}}"#);
    fake.take("term-1", "hersir-tui");
    assert_eq!(notes.recv_timeout(SECOND).unwrap(), Note::Taken { id: "term-1".into(), by: "hersir-tui".into() }, "the one without by is dropped");
}

#[test]
fn a_dropped_connection_ends_the_waiting_calls_and_says_so_once_last() {
    let fake = FakeHersir::start();
    let (c, notes) = connect(&fake);
    let c = Arc::new(c);
    c.watch(&["rows-changed"]).unwrap();
    fake.delay("list_tasks", Duration::from_secs(10));
    let waiting = {
        let c = c.clone();
        std::thread::spawn(move || c.call("list_tasks", json!({"filter": {}})))
    };
    assert!(crate::fake::wait_until(SECOND, || fake.calls().iter().any(|(cmd, _)| cmd == "list_tasks")));
    fake.emit("rows-changed", json!({"table": "tasks"}));
    assert!(matches!(notes.recv_timeout(SECOND).unwrap(), Note::Event { .. }));
    let t = Instant::now();
    fake.drop_all();
    assert_eq!(waiting.join().unwrap(), Err(CallError::Lost));
    assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
    assert_eq!(notes.recv_timeout(SECOND).unwrap(), Note::Closed);
    assert!(notes.recv_timeout(Duration::from_millis(200)).is_err(), "nothing after Closed");
    assert!(!c.is_open());
    assert_eq!(c.call("you_id", json!({})), Err(CallError::Lost));
    assert_eq!(CallError::Lost.to_string(), "The connection to Hersir ended.");
    // close: the client ends it itself; Hersir sees it end once the client is gone
    let (c2, notes2) = connect(&fake);
    assert_eq!(connections_once_counted(&fake, 1), 1);
    c2.close();
    assert_eq!(notes2.recv_timeout(SECOND).unwrap(), Note::Closed);
    assert!(!c2.is_open());
    assert_eq!(c2.call("you_id", json!({})), Err(CallError::Lost));
    drop(c2);
    assert!(crate::fake::wait_until(SECOND, || fake.connections() == 0));
    // a client dropped without close ends its connection too
    let (c3, _) = connect(&fake);
    drop(c3);
    assert!(crate::fake::wait_until(SECOND, || fake.connections() == 0));
}

#[test]
fn versions_compare_by_their_three_numbers() {
    assert!(client::older("0.22.2", "0.22.10"));
    assert!(!client::older("0.22.10", "0.22.2"));
    assert!(client::older("0.9.9", "0.10.0"));
    assert!(!client::older("0.22.2", "0.22.2"));
    assert!(!client::older("0.22.2-beta.1", "0.22.2"));
    assert!(!client::older("v1.0.0", "0.99.0"));
    assert!(client::older("0.22.2", "1.0.0"));
}
