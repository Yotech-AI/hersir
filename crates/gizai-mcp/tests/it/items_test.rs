//! GA-435 QA: the server's own items as MCP resources, at the protocol level (`handle_in`, `serve`), with a fake server whose
//! items the test changes.
//! - A connection that lists items (`Tools::lists_items`) gets `resources` with `listChanged: true` at `initialize`, its items in
//!   `resources/list` in one page (no `nextCursor`) as `application/json`, no `description` for none, after the MCP Apps
//!   views when the client declared them; `resources/read` answers the item's JSON as compact text, `resource not found:
//!   <uri>` (-32002) for none, and -32603 when the items can't be read.
//! - A connection that doesn't list them gets exactly what it got before.
//! - `serve`'s watch (real clock): nothing before `initialize`; a change is told within `ITEMS_POLL`; ten changes within a
//!   second are told once or twice; a change the list doesn't show (order only) or that was undone is not told; the next
//!   `resources/list` has the change. The notification is `{"jsonrpc":"2.0","method":"notifications/resources/list_changed"}`.
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gizai_mcp::{
    APP_MIME, AppView, ITEM_MIME, ITEMS_GAP, ITEMS_POLL, Item, LIST_CHANGED_METHOD, RESOURCE_NOT_FOUND, Session, ToolDef, Tools, handle_in,
    serve,
};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream, Lines, ReadHalf, WriteHalf};

/// A board the test changes: its items, the change counter, and whether reading them fails.
#[derive(Default)]
struct Board {
    items: Mutex<Vec<Item>>,
    seq: AtomicI64,
    broken: AtomicBool,
    reads: AtomicUsize,
}

impl Board {
    fn set(&self, items: Vec<Item>) {
        *self.items.lock().unwrap() = items;
        self.seq.fetch_add(1, Ordering::SeqCst);
    }
    fn edit(&self, f: impl FnOnce(&mut Vec<Item>)) {
        f(&mut self.items.lock().unwrap());
        self.seq.fetch_add(1, Ordering::SeqCst);
    }
}

/// A server that lists the board's items (`lists`), and has one MCP Apps view for a client that declared them.
#[derive(Clone)]
struct Server {
    board: Arc<Board>,
    lists: bool,
}

fn item(uri: &str, name: &str, description: Option<&str>) -> Item {
    Item { uri: uri.into(), name: name.into(), description: description.map(String::from) }
}

fn cards() -> Vec<Item> {
    vec![
        item("task://GA-12", "GA-12 - Fix the login", Some("Giz AI · In progress")),
        item("task://GA-13", "GA-13 - Done one", Some("Giz AI · Done")),
        item("project://GA", "GA - Giz AI", None),
        item("person://p1", "Jefsev", Some("@jefsev")),
    ]
}

impl Server {
    fn new(lists: bool) -> Self {
        let board = Arc::new(Board::default());
        board.set(cards());
        Server { board, lists }
    }
}

impl Tools for Server {
    fn list(&self) -> Vec<ToolDef> {
        vec![ToolDef { name: "echo".into(), description: "Returns its input.".into(), input_schema: json!({"type": "object"}), read_only: true,
            meta: None }]
    }
    async fn call(&self, _name: &str, args: Value) -> Result<Value, String> {
        Ok(args)
    }
    fn apps(&self) -> Vec<AppView> {
        vec![AppView { uri: "ui://test/app.html".into(), name: "Test view".into(), description: "A view.".into(), html: "<p>".into(),
            ui: Value::Null }]
    }
    fn lists_items(&self) -> bool {
        self.lists
    }
    async fn items(&self) -> Result<Vec<Item>, String> {
        self.board.reads.fetch_add(1, Ordering::SeqCst);
        if self.board.broken.load(Ordering::SeqCst) {
            return Err("the database is gone".into());
        }
        Ok(self.board.items.lock().unwrap().clone())
    }
    async fn read_item(&self, uri: &str) -> Result<Option<Value>, String> {
        if self.board.broken.load(Ordering::SeqCst) {
            return Err("the database is gone".into());
        }
        let items = self.board.items.lock().unwrap().clone();
        Ok(items.iter().find(|i| i.uri == uri).map(|i| json!({"task": {"name": i.name, "text": "Ünïcode · \"quoted\""}})))
    }
    fn items_seq(&self) -> i64 {
        self.board.seq.load(Ordering::SeqCst)
    }
}

fn req(id: i64, method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
}

fn claude_code() -> Value {
    json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "claude-code", "version": "2.1.337"}})
}

fn apps_client() -> Value {
    json!({"protocolVersion": "2025-06-18", "clientInfo": {"name": "claude-ai", "version": "0"},
           "capabilities": {"extensions": {"io.modelcontextprotocol/ui": {"mimeTypes": [APP_MIME]}}}})
}

async fn ask<T: Tools>(tools: &T, session: &mut Session, msg: Value) -> Value {
    handle_in(tools, session, &msg).await.expect("a request gets an answer")
}

#[test]
fn the_constants_are_the_cards() {
    assert_eq!(ITEM_MIME, "application/json");
    assert_eq!(LIST_CHANGED_METHOD, "notifications/resources/list_changed");
    assert_eq!(RESOURCE_NOT_FOUND, -32002);
    assert_eq!(ITEMS_GAP, Duration::from_secs(5), "at most one notification every 5 seconds");
    assert!(ITEMS_POLL < ITEMS_GAP, "a first change is told well within 5 seconds");
    assert_eq!(item("task://X-1", "X-1 - A", None).to_json(), json!({"uri": "task://X-1", "name": "X-1 - A", "mimeType": "application/json"}));
    assert_eq!(item("task://X-1", "X-1 - A", Some("P · To do")).to_json(),
        json!({"uri": "task://X-1", "name": "X-1 - A", "mimeType": "application/json", "description": "P · To do"}));
}

#[tokio::test]
async fn a_connection_that_lists_items_declares_resources_with_list_changed_and_lists_them_in_one_page() {
    let server = Server::new(true);
    let mut s = Session::default();
    let init = ask(&server, &mut s, req(1, "initialize", claude_code())).await;
    assert_eq!(init["result"]["capabilities"]["resources"], json!({"listChanged": true}), "{init}");
    assert!(init["result"]["capabilities"]["tools"].is_object(), "{init}");
    assert!(init["result"]["capabilities"].get("extensions").is_none(), "Claude Code declared no MCP Apps: {init}");
    assert_eq!(init["result"]["serverInfo"]["name"], "hersir");

    let list = ask(&server, &mut s, req(2, "resources/list", json!({}))).await;
    assert!(list["result"].get("nextCursor").is_none(), "one page: {list}");
    assert_eq!(list["result"]["resources"], json!([
        {"uri": "task://GA-12", "name": "GA-12 - Fix the login", "description": "Giz AI · In progress", "mimeType": "application/json"},
        {"uri": "task://GA-13", "name": "GA-13 - Done one", "description": "Giz AI · Done", "mimeType": "application/json"},
        {"uri": "project://GA", "name": "GA - Giz AI", "mimeType": "application/json"},
        {"uri": "person://p1", "name": "Jefsev", "description": "@jefsev", "mimeType": "application/json"},
    ]), "{list}");
    // a cursor asks for nothing else: still the one page
    let again = ask(&server, &mut s, req(3, "resources/list", json!({"cursor": "2"}))).await;
    assert_eq!(again["result"]["resources"], list["result"]["resources"]);
    assert_eq!(ask(&server, &mut s, req(4, "resources/templates/list", json!({}))).await["result"], json!({"resourceTemplates": []}));
}

#[tokio::test]
async fn a_large_board_comes_in_one_page_too() {
    let server = Server::new(true);
    server.board.set((1..=3000).map(|n| item(&format!("task://GA-{n}"), &format!("GA-{n} - Card {n}"), Some("Giz AI · To do"))).collect());
    let mut s = Session::default();
    ask(&server, &mut s, req(1, "initialize", claude_code())).await;
    let list = ask(&server, &mut s, req(2, "resources/list", json!({}))).await;
    assert_eq!(list["result"]["resources"].as_array().unwrap().len(), 3000);
    assert!(list["result"].get("nextCursor").is_none());
}

#[tokio::test]
async fn reading_an_item_answers_its_json_as_text_and_an_unknown_one_resource_not_found() {
    let server = Server::new(true);
    let mut s = Session::default();
    ask(&server, &mut s, req(1, "initialize", claude_code())).await;
    let read = ask(&server, &mut s, req(2, "resources/read", json!({"uri": "task://GA-12"}))).await;
    let contents = read["result"]["contents"].as_array().unwrap();
    assert_eq!(contents.len(), 1, "{read}");
    assert_eq!(contents[0]["uri"], "task://GA-12");
    assert_eq!(contents[0]["mimeType"], "application/json");
    let text = contents[0]["text"].as_str().unwrap();
    let v: Value = serde_json::from_str(text).expect("the text is JSON");
    assert_eq!(v, json!({"task": {"name": "GA-12 - Fix the login", "text": "Ünïcode · \"quoted\""}}));
    assert!(contents[0].get("_meta").is_none() && contents[0].get("blob").is_none(), "{read}");

    let nope = ask(&server, &mut s, req(3, "resources/read", json!({"uri": "task://NOPE-1"}))).await;
    assert_eq!(nope["error"]["code"], -32002, "{nope}");
    assert_eq!(nope["error"]["message"], "resource not found: task://NOPE-1", "{nope}");
    assert!(nope.get("result").is_none());
    // a view's URI is no item of a client that declared no MCP Apps
    let view = ask(&server, &mut s, req(4, "resources/read", json!({"uri": "ui://test/app.html"}))).await;
    assert_eq!(view["error"]["code"], -32002, "{view}");
    let no_uri = ask(&server, &mut s, req(5, "resources/read", json!({}))).await;
    assert_eq!(no_uri["error"]["code"], -32602, "{no_uri}");
}

#[tokio::test]
async fn items_that_cant_be_read_answer_an_internal_error_not_an_empty_list() {
    let server = Server::new(true);
    server.board.broken.store(true, Ordering::SeqCst);
    let mut s = Session::default();
    ask(&server, &mut s, req(1, "initialize", claude_code())).await;
    let list = ask(&server, &mut s, req(2, "resources/list", json!({}))).await;
    assert_eq!(list["error"]["code"], -32603, "{list}");
    assert!(list["error"]["message"].as_str().unwrap().contains("the database is gone"), "{list}");
    let read = ask(&server, &mut s, req(3, "resources/read", json!({"uri": "task://GA-12"}))).await;
    assert_eq!(read["error"]["code"], -32603, "{read}");
}

#[tokio::test]
async fn a_client_with_mcp_apps_on_such_a_connection_gets_its_views_first_then_the_items() {
    let server = Server::new(true);
    let mut s = Session::default();
    let init = ask(&server, &mut s, req(1, "initialize", apps_client())).await;
    assert_eq!(init["result"]["capabilities"]["resources"], json!({"listChanged": true}), "{init}");
    let list = ask(&server, &mut s, req(2, "resources/list", json!({}))).await;
    let uris: Vec<&str> = list["result"]["resources"].as_array().unwrap().iter().map(|r| r["uri"].as_str().unwrap()).collect();
    assert_eq!(uris, ["ui://test/app.html", "task://GA-12", "task://GA-13", "project://GA", "person://p1"], "{list}");
    let view = ask(&server, &mut s, req(3, "resources/read", json!({"uri": "ui://test/app.html"}))).await;
    assert_eq!(view["result"]["contents"][0]["mimeType"], APP_MIME, "{view}");
}

#[tokio::test]
async fn a_connection_that_doesnt_list_items_gets_what_it_got_before() {
    let server = Server::new(false);
    let mut s = Session::default();
    let init = ask(&server, &mut s, req(1, "initialize", claude_code())).await;
    assert!(init["result"]["capabilities"].get("resources").is_none(), "{init}");
    for (i, method) in ["resources/list", "resources/templates/list", "resources/read"].iter().enumerate() {
        let r = ask(&server, &mut s, req(2 + i as i64, method, json!({"uri": "task://GA-12"}))).await;
        assert_eq!(r["error"]["code"], -32601, "{method}: {r}");
        assert_eq!(r["error"]["message"], format!("method not found: {method}"));
    }
    // Claude Desktop with MCP Apps: only its views, and resources without listChanged
    let mut s = Session::default();
    let init = ask(&server, &mut s, req(1, "initialize", apps_client())).await;
    assert_eq!(init["result"]["capabilities"]["resources"], json!({"listChanged": false}), "as before GA-435: {init}");
    let list = ask(&server, &mut s, req(2, "resources/list", json!({}))).await;
    let uris: Vec<&str> = list["result"]["resources"].as_array().unwrap().iter().map(|r| r["uri"].as_str().unwrap()).collect();
    assert_eq!(uris, ["ui://test/app.html"], "{list}");
    let r = ask(&server, &mut s, req(3, "resources/read", json!({"uri": "task://GA-12"}))).await;
    assert_eq!(r["error"]["code"], -32002, "{r}");
    assert_eq!(server.board.reads.load(Ordering::SeqCst), 0, "items never read for such a connection");
}

// ---- serve's watch, on the real clock (ITEMS_POLL 1 s, ITEMS_GAP 5 s); the tests run side by side ----

struct Client {
    lines: Lines<BufReader<ReadHalf<DuplexStream>>>,
    w: WriteHalf<DuplexStream>,
    next: i64,
    task: tokio::task::JoinHandle<std::io::Result<()>>,
}

impl Client {
    fn start(server: Server) -> Self {
        let (client, srv) = tokio::io::duplex(1 << 20);
        let (sr, sw) = tokio::io::split(srv);
        let task = tokio::spawn(async move { serve(BufReader::new(sr), sw, &server).await });
        let (cr, cw) = tokio::io::split(client);
        Client { lines: BufReader::new(cr).lines(), w: cw, next: 1, task }
    }

    async fn send(&mut self, msg: Value) {
        self.w.write_all(format!("{msg}\n").as_bytes()).await.unwrap();
        self.w.flush().await.unwrap();
    }

    /// Sends a request and gives its answer, and the notifications that came before it.
    async fn request(&mut self, method: &str, params: Value) -> (Value, Vec<Value>) {
        let id = self.next;
        self.next += 1;
        self.send(req(id, method, params)).await;
        let mut notes = vec![];
        loop {
            let line = tokio::time::timeout(Duration::from_secs(30), self.lines.next_line()).await.expect("an answer").unwrap().unwrap();
            let v: Value = serde_json::from_str(&line).unwrap();
            if v["id"] == id {
                return (v, notes);
            }
            notes.push(v);
        }
    }

    /// The lines that come within `d`.
    async fn notes_within(&mut self, d: Duration) -> Vec<Value> {
        let end = tokio::time::Instant::now() + d;
        let mut out = vec![];
        while let Ok(line) = tokio::time::timeout_at(end, self.lines.next_line()).await {
            out.push(serde_json::from_str(&line.unwrap().unwrap()).unwrap());
        }
        out
    }

    /// The next line within `d`, and how long it took.
    async fn next_within(&mut self, d: Duration) -> Option<(Value, Duration)> {
        let at = tokio::time::Instant::now();
        let line = tokio::time::timeout(d, self.lines.next_line()).await.ok()?.unwrap()?;
        Some((serde_json::from_str(&line).unwrap(), at.elapsed()))
    }
}

fn list_changed() -> Value {
    json!({"jsonrpc": "2.0", "method": "notifications/resources/list_changed"})
}

/// A bit more than one poll: what a first change after a quiet while takes at most to be told.
const ONE_POLL: Duration = Duration::from_millis(2500);

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_told_before_initialize_and_a_new_card_is_told_within_a_poll_and_listed_next() {
    let server = Server::new(true);
    let board = server.board.clone();
    let mut c = Client::start(server);
    // before the client's initialize the watch says nothing, whatever changes
    board.edit(|i| i.push(item("task://GA-14", "GA-14 - Early", Some("Giz AI · To do"))));
    assert!(c.notes_within(ONE_POLL).await.is_empty());

    let (init, notes) = c.request("initialize", claude_code()).await;
    assert!(notes.is_empty());
    assert_eq!(init["result"]["capabilities"]["resources"]["listChanged"], true);
    c.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).await;
    assert!(c.notes_within(ONE_POLL).await.is_empty(), "nothing changed since initialize");

    // a card is created: told within a poll (well within 5 seconds), and the next list has it
    board.edit(|i| i.push(item("task://GA-15", "GA-15 - New card", Some("Giz AI · To do"))));
    let (note, took) = c.next_within(ITEMS_GAP).await.expect("told within 5 seconds");
    assert_eq!(note, list_changed());
    assert!(took <= ONE_POLL, "after a quiet while: within one poll, took {took:?}");
    let (list, notes) = c.request("resources/list", json!({})).await;
    assert!(notes.is_empty());
    assert!(list["result"]["resources"].as_array().unwrap().iter().any(|r| r["uri"] == "task://GA-15"), "{list}");
    assert!(c.notes_within(Duration::from_secs(3)).await.is_empty(), "told once");
    c.w.shutdown().await.unwrap();
    tokio::time::timeout(Duration::from_secs(5), c.task).await.expect("serve ends with the connection").unwrap().unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn renaming_moving_and_archiving_a_card_are_each_told() {
    type Change = fn(&mut Vec<Item>);
    let changes: [(&str, Change); 3] = [
        ("rename", |i| i[0].name = "GA-12 - Fix the login page".into()),
        ("move", |i| i[0].description = Some("Giz AI · Testing".into())),
        ("archive", |i| {
            i.remove(1);
        }),
    ];
    for (what, change) in changes {
        let server = Server::new(true);
        let board = server.board.clone();
        let mut c = Client::start(server);
        c.request("initialize", claude_code()).await;
        board.edit(change);
        let (note, _) = c.next_within(ITEMS_GAP).await.unwrap_or_else(|| panic!("{what}: told within 5 seconds"));
        assert_eq!(note, list_changed(), "{what}");
        let (list, _) = c.request("resources/list", json!({})).await;
        let got: Vec<Item> = list["result"]["resources"].as_array().unwrap().iter()
            .map(|r| Item { uri: r["uri"].as_str().unwrap().into(), name: r["name"].as_str().unwrap().into(),
                            description: r["description"].as_str().map(String::from) }).collect();
        assert_eq!(got, *board.items.lock().unwrap(), "{what}: the next list is the board as it is");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_card_moved_up_or_down_in_its_column_is_not_told() {
    let server = Server::new(true);
    let board = server.board.clone();
    let mut c = Client::start(server);
    c.request("initialize", claude_code()).await;
    board.edit(|i| i.swap(0, 1));
    board.edit(|i| i.swap(2, 3));
    assert!(c.notes_within(Duration::from_secs(3)).await.is_empty(), "the counter moved, the list shows nothing new");
    // a write that changes nothing the list shows (a comment, a run): the counter moves, nothing is told
    board.edit(|_| {});
    assert!(c.notes_within(ONE_POLL).await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_undone_while_it_waits_for_the_gap_is_not_told() {
    let server = Server::new(true);
    let board = server.board.clone();
    let mut c = Client::start(server);
    c.request("initialize", claude_code()).await;
    board.edit(|i| i[0].name = "Changed".into());
    assert_eq!(c.next_within(ITEMS_GAP).await.expect("told").0, list_changed());
    // the next change waits for the gap; it is undone meanwhile
    board.edit(|i| i[0].name = "Changed again".into());
    tokio::time::sleep(Duration::from_millis(1500)).await;
    board.edit(|i| i[0].name = "Changed".into());
    assert!(c.notes_within(Duration::from_secs(6)).await.is_empty(), "back to what the client was told about");
    // and a change after that is told again
    board.edit(|i| i[0].name = "Changed for real".into());
    assert_eq!(c.notes_within(ITEMS_GAP).await, [list_changed()]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ten_changes_within_a_second_are_told_once_or_twice() {
    let server = Server::new(true);
    let board = server.board.clone();
    let mut c = Client::start(server);
    c.request("initialize", claude_code()).await;
    for n in 0..10 {
        board.edit(|i| i.push(item(&format!("task://GA-{}", 100 + n), &format!("GA-{} - Busy", 100 + n), Some("Giz AI · To do"))));
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let notes = c.notes_within(Duration::from_secs(8)).await;
    assert!((1..=2).contains(&notes.len()), "{notes:?}");
    assert!(notes.iter().all(|n| *n == list_changed()), "{notes:?}");
    let (list, _) = c.request("resources/list", json!({})).await;
    assert_eq!(list["result"]["resources"].as_array().unwrap().len(), cards().len() + 10, "the last list has all ten");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_busy_board_is_told_at_most_once_every_five_seconds() {
    let server = Server::new(true);
    let board = server.board.clone();
    let mut c = Client::start(server);
    c.request("initialize", claude_code()).await;
    let start = tokio::time::Instant::now();
    // a change every 200 ms for 16 s
    let changer = tokio::spawn(async move {
        for n in 0..80 {
            board.edit(|i| i[0].name = format!("GA-12 - Version {n}"));
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    });
    let mut times = vec![];
    let end = start + Duration::from_secs(16);
    while let Ok(line) = tokio::time::timeout_at(end, c.lines.next_line()).await {
        let v: Value = serde_json::from_str(&line.unwrap().unwrap()).unwrap();
        assert_eq!(v, list_changed());
        times.push(start.elapsed());
    }
    changer.await.unwrap();
    assert!((3..=4).contains(&times.len()), "about one every 5 s over 16 s: {times:?}");
    for w in times.windows(2) {
        assert!(w[1] - w[0] >= ITEMS_GAP - Duration::from_millis(50), "{times:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_connection_that_doesnt_list_items_is_never_told() {
    let server = Server::new(false);
    let board = server.board.clone();
    let mut c = Client::start(server);
    c.request("initialize", claude_code()).await;
    board.edit(|i| i.clear());
    assert!(c.notes_within(Duration::from_secs(3)).await.is_empty());
    let (r, _) = c.request("resources/list", json!({})).await;
    assert_eq!(r["error"]["code"], -32601);
    assert_eq!(c.request("tools/list", json!({})).await.0["result"]["tools"][0]["name"], "echo");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_resources_list_before_initialize_starts_the_watch_with_what_the_client_got() {
    let server = Server::new(true);
    let board = server.board.clone();
    let mut c = Client::start(server);
    let (list, _) = c.request("resources/list", json!({})).await;
    assert_eq!(list["result"]["resources"].as_array().unwrap().len(), cards().len());
    board.edit(|i| i.push(item("task://GA-20", "GA-20 - After the list", None)));
    assert_eq!(c.next_within(ITEMS_GAP).await.expect("told").0, list_changed());
}

#[tokio::test(flavor = "multi_thread")]
async fn tools_still_answer_on_a_connection_that_lists_items() {
    let server = Server::new(true);
    let mut c = Client::start(server);
    c.request("initialize", claude_code()).await;
    let (r, _) = c.request("tools/call", json!({"name": "echo", "arguments": {"a": 1}})).await;
    assert_eq!(r["result"]["isError"], false, "{r}");
    let (r, _) = c.request("ping", json!({})).await;
    assert_eq!(r["result"], json!({}), "{r}");
}
