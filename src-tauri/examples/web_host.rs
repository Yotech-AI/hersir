//! The PWA's end-to-end harness (GA-396): a local Hersir through the fake Hersir Cloud, for the web app's Playwright
//! tests (playwright.config.ts starts it) and for trying the PWA by hand. Linux and macOS: the fake Claude Code is Python.
//!
//! `cargo run -p gizai --example web_host -- --fixture <file.json> [--control <port>] [--data <dir>] [--cloud <port>]`
//!
//! It starts, in this one process:
//! - the fake Hersir Cloud (gizai-cloud-client's `fake`) on 127.0.0.1 (`--cloud`, any free port by default), with its
//!   relay, its Reverb and its R2;
//! - "PC", a Hersir on a data folder of its own (`--data`, emptied first; `hersir-web-e2e` in the system's temp folder by
//!   default) and a keychain in memory, signed in to the fake, with *Use from other devices* on and its Chief (named
//!   Chief, chat on) worked by the fake Claude Code `crates/gizai-agents/tests/fake-claude-chat.py` and the MCP shim
//!   (`hersir-mcp`, built when missing). HT-157: that fake is started with `FAKE_HAND_CARDS=1`, so a "create task" in
//!   the Chief's chat is handed to the project's Coordinator. The host still refuses the Chief's own create_task
//!   (HT-46). The Rust tests don't set the variable. It runs its devices' calls with the real commands (Tauri's mock app),
//!   as the remote tests' host does;
//! - "Browser", a web device of the account (kind `web`, its own X25519 and Ed25519 keys and token), which PC trusts as
//!   soon as it is signed in to the account (HT-176: nothing pairs them; scope `full`, so a phone may approve the Chief's
//!   calls), written to `--fixture` as the PWA's test fixture (src/web/device.ts): `HERSIR_WEB_FIXTURE=<that file> npm run
//!   web`, or `npm run build:web` with it.
//!
//! Then it answers on 127.0.0.1:<control> (14396 by default) with what tests read, as JSON, for any origin:
//! - `GET /ready`: once all of the above is up: the fake's address, PC's and the device's ids and the fixture's path;
//! - `GET /relayed`: every `client-m` the fake relay passed on, in order: its channel, its sender and its `data`
//!   (`{s, n, p, of, d}`, `d` the base64 of a Noise message);
//! - `GET /received`: every byte the fake and its R2 received over HTTP, R2's uploads included, as base64 (`bytes`);
//! - `GET /blobs`: the relay's blobs (sender, receiver, sealed size, sent, deleted) with their sealed bytes as base64;
//! - `GET /calls`: the calls the fake answered (method, path, status);
//! - `GET /chat`: PC's chats with its Chief, oldest first: each message's role, text and files (name, size and SHA-256
//!   as PC stored them, and the size and SHA-256 of the copy in the Chief's folder);
//! - `GET /prompts`: the prompts the fake Claude Code got, in order;
//! - `GET /pending?thread=<id>`: that chat's kept calls, oldest first: id, tool, arguments, status and what happened;
//! - `GET /task?id=<KEY-n>`: a card's title, hold and hold kind;
//! - GA-397: `GET /signin` (the web client's id `hersir-web-test`, the account's email, password, authenticator code and
//!   recovery code for the fake's sign-in pages) and `GET /devices` (the account's devices PC hosts; HT-154: with each
//!   one's `pushKinds`).
//!
//! And does what a test asks (`POST`, GA-397): `/remove?device=<id>` (PC's Remove from account) and
//! `/revoke?device=<id>` (the account page removes it). HT-178: `/forget?device=<id>` takes a device off the account as if
//! it had never been on it (a test's own computer, so the next test's list of computers doesn't have it), and
//! `/account?email=<address>` makes another account (no computer on it), which signs in with `/signin`'s password and code. HT-10: `/earlier?word=<w>` makes an earlier chat ("Earlier chat
//! <w>", after the chat you write in is kept) and `/item?word=<w>[&thread=<id>]` has the Chief ask "Question <w>" in a chat
//! (the one you write in by default), an item that waits for you; `/settle` dismisses every item that waits.
//! HT-188: `/jobs?on=true` puts PC's chats on the fake whose answers leave background jobs running
//! (`crates/gizai-agents/tests/fake-claude-jobs.py`: `JOB <id>` in a message starts one), `on=false[&since=<on=true's since>]` on the usual one again, without the main chat's messages since then, and
//! `/end-job?id=<id>[&wake=<words>]` ends a job; with `wake` the chat then gets an answer of its own about it.
//!
//! HT-137, Teams on app.hersir.dev (values percent-decoded): `POST /teams/workspace?name=<n>[&status=none|active|past_due|
//! read_only|lapsed][&seats=<n>][&owner=<email>]` (the account owns it, or that email's account; active, 5 seats by default;
//! `{ id, memberId }`), `/teams/member?ws=&email=&role=[&name=]` (an account with that email joins, made when missing:
//! `{ memberId, accountId }`), `/teams/role?ws=&role=[&email=]` (the account's, or that email's, role),
//! `/teams/invite?ws=&email=&role=` (sent by its first owner: `{ id, token, link }`, link `/invite#t=<token>`),
//! `/teams/expire-invite?id=`, `/teams/status?ws=&status=[&seats=]` (the workspace's plan: the API's `status` is `active` for
//! `none`, `active` and `past_due`), `/teams/tamper?ws=&seq=` (that audit event changes, its hash doesn't),
//! `/teams/sign-head?ws=[&day=]` (signs the log's end, as the server does each night: there is no head before),
//! `/teams/prune-audit?ws=&seq=` (cuts the log after that event, as after a year), `/teams/expire-claims?ws=` and `/teams/plan?status=none|active|cancelled|past_due|lapsed` (the account's
//! Personal plan); `GET /teams/invites?ws=`, `GET /teams/audit?ws=` and `GET /teams/audit-key`. The authenticator's code
//! for admin calls is `/signin`'s `code`.
//!
//! HT-138, a workspace's read-only board on app.hersir.dev: a sharing computer (a desktop device of the account with that
//! email, the fixture's account by default, registered once and opening the workspace) does over the fake's API what
//! Hersir on it would. `POST /teams/share?ws=&key=&name=[&email=]` shares a project (`POST …/projects`): its team's columns
//! To do, In progress, Review and Done; KEY-1 "Sign-in page" in To do, assigned to the sharer, with a comment; KEY-2 "Board on the
//! web" in In progress, with a run going (Frontend on Claude Code, started 12 minutes ago); KEY-3 "Release notes" in Done; it
//! answers `{ projectId, teamId, memberId, columns: { <name>: <id> }, cards: { <KEY-n>: <id> } }`.
//! `POST /teams/change?ws=&tbl=&row=&cols=<JSON object>[&op=update|insert|delete][&email=]` sends one change
//! (`POST …/changes`), as the sharing computer's outbox would: `{ accepted, refused }`; Hersir Cloud rings `ws.changed`.
//! `POST /teams/unshare?ws=&project=[&email=]` stops sharing it. `POST /teams/forget?ws=[&seq=]` makes the fake forget the
//! workspace's changes up to `seq` (its newest by default), so a web app further behind gets `410 too_old` and loads the
//! rows again. `POST /teams/ring?on=false` makes Hersir Cloud's `ws.changed` go to no one (`on=true` rings again), as when
//! it couldn't send them: a web app then catches up only when it asks. `GET /teams/feed?ws=` is the workspace's feed as the
//! fake keeps it.
//!
//! To sign the PWA itself in, build it without a fixture:
//! `HERSIR_WEB_CLOUD=<the fake's address> VITE_HERSIR_WEB_CLIENT_ID=hersir-web-test npx vite build --mode web` (start the
//! harness with `--cloud <port>` so the address is known before the build).
//!
//! `HERSIR_WEB_HOST_DEBUG=1` prints each of PC's events as it tells its window. It runs until it is stopped. Nothing of
//! it touches the Hersir you use: its own data folder, a keychain in memory, the fake Hersir Cloud and the fake Claude
//! Code.

#[cfg(not(unix))]
fn main() {
    eprintln!("web_host: the fake Claude Code is a Python script, which runs only on Linux and macOS.");
    std::process::exit(2);
}

#[cfg(unix)]
fn main() {
    harness::main();
}

#[cfg(unix)]
mod harness {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    use gizai_cloud_client::api::{Api, NewDevice};
    use gizai_cloud_client::fake::{self, FakeCloud, Options};
    use gizai_cloud_client::keys::DeviceKeys;
    use gizai_cloud_client::workspaces::{ChangeOut, ChangesIn, NewSharedProject};
    use gizai_core::model::{AgentInput, ProjectInput};
    use gizai_lib::cloud::{self, Config};
    use gizai_lib::remote::{self, RemoteChange, dispatch, events};
    use gizai_lib::{AppState, runs};
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};

    const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
    const FAKE_CHAT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-chat.py");
    /// HT-188: the fake whose answers leave background jobs running (`POST /jobs?on=true`).
    const FAKE_JOBS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude-jobs.py");
    const HOST_NAME: &str = "PC";
    const DEVICE_NAME: &str = "Browser";

    struct Args {
        fixture: PathBuf,
        control: u16,
        cloud: u16,
        data: PathBuf,
    }

    fn args() -> Args {
        let mut a = std::env::args().skip(1);
        let (mut fixture, mut control, mut cloud, mut data) = (None, 14396u16, 0u16, None);
        while let Some(flag) = a.next() {
            let mut value = || a.next().unwrap_or_else(|| fail(&format!("{flag} needs a value")));
            match flag.as_str() {
                "--fixture" => fixture = Some(PathBuf::from(value())),
                "--control" => control = port(&value()),
                "--cloud" => cloud = port(&value()),
                "--data" => data = Some(PathBuf::from(value())),
                _ => fail(&format!("unknown argument {flag}: --fixture <file.json> [--control <port>] [--data <dir>] [--cloud <port>]")),
            }
        }
        Args {
            fixture: fixture.unwrap_or_else(|| fail("--fixture <file.json> is needed: where the PWA's device is written")),
            control,
            cloud,
            data: data.unwrap_or_else(|| std::env::temp_dir().join("hersir-web-e2e")),
        }
    }

    fn port(p: &str) -> u16 {
        p.trim().parse().unwrap_or_else(|_| fail(&format!("\"{p}\" isn't a port")))
    }

    fn fail(why: &str) -> ! {
        eprintln!("web_host: {why}");
        std::process::exit(2);
    }

    fn b64(b: &[u8]) -> String {
        STANDARD.encode(b)
    }

    fn key32(text: &str, what: &str) -> [u8; 32] {
        STANDARD.decode(text).ok().and_then(|b| <[u8; 32]>::try_from(b.as_slice()).ok())
            .unwrap_or_else(|| fail(&format!("{what} isn't the base64 of 32 bytes")))
    }

    fn until<T>(what: &str, secs: u64, mut ok: impl FnMut() -> Option<T>) -> T {
        let end = Instant::now() + Duration::from_secs(secs);
        loop {
            if let Some(t) = ok() {
                return t;
            }
            if Instant::now() >= end {
                fail(&format!("timed out after {secs} s: {what}"));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// The MCP shim the Chief's Claude Code starts: target/debug/hersir-mcp, built when missing.
    fn shim() -> PathBuf {
        let path = Path::new(ROOT).join("target/debug/hersir-mcp");
        if !path.is_file() {
            eprintln!("web_host: building hersir-mcp (the crate gizai-mcp)…");
            let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
            let ok = std::process::Command::new(cargo).args(["build", "-q", "-p", "gizai-mcp"]).current_dir(ROOT)
                .status().map(|s| s.success()).unwrap_or(false);
            if !ok || !path.is_file() {
                fail("could not build hersir-mcp (the crate gizai-mcp)");
            }
        }
        path
    }

    /// The fake's sign-in page, opened in the background as a browser would.
    fn browser(url: &str) -> Result<(), String> {
        let url = url.to_string();
        std::thread::spawn(move || {
            let _ = fake::browse(&url);
        });
        Ok(())
    }

    /// PC: a Hersir on `dir`, signed in to the fake, with its Chief and a project, running its devices' calls.
    fn host(f: &FakeCloud, dir: &Path) -> (AppState, tauri::App<tauri::test::MockRuntime>) {
        let mut st = gizai_lib::test_state(dir);
        st.cloud.set_config(Config { server: f.url().to_string(), client_id: cloud::CLIENT_ID.into(), entitlement_key: Some(f.entitlement_key()) });
        // the chat's events reach the device through the session, as on a real host; HERSIR_WEB_HOST_DEBUG=1 prints each
        let debug = std::env::var_os("HERSIR_WEB_HOST_DEBUG").is_some();
        st.notify = events::tap(st.remote.clone(), Arc::new(move |n: runs::Note| {
            if debug {
                let (event, payload) = n.event();
                eprintln!("web_host: {event} {}", payload.to_string().chars().take(120).collect::<String>());
            }
        }));
        st.remote.set_battery(false);
        st.mcp_shim = Some(shim());
        st.db.write(None, |w| {
            w.conn().execute("UPDATE devices SET name = ?1 WHERE is_self = 1", [HOST_NAME])?;
            Ok(())
        }).unwrap_or_else(|e| fail(&format!("PC's name: {e}")));
        gizai_core::settings::set(&st.db, "claude_bin", &FAKE_CHAT.to_string()).unwrap_or_else(|e| fail(&format!("the fake Claude Code: {e}")));
        gizai_core::projects::create(&st.db, &st.you_id, ProjectInput { name: "Kade portal".into(), key: "KADE".into(), ..Default::default() })
            .unwrap_or_else(|e| fail(&format!("a project: {e}")));
        let team = gizai_core::team::list(&st.db).ok().and_then(|t| t.into_iter().next()).unwrap_or_else(|| fail("PC has no team")).id;
        gizai_core::team::add_agent(&st.db, &st.you_id, &team, AgentInput {
            name: gizai_core::seed::CHIEF.into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() })
            .unwrap_or_else(|e| fail(&format!("the Chief: {e}")));
        let mcp_st = st.clone();
        tauri::async_runtime::block_on(async move { gizai_lib::mcp::start(&mcp_st) })
            .unwrap_or_else(|e| fail(&format!("the MCP server: {e}")));
        let app = tauri::test::mock_builder().manage(st.clone()).build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap_or_else(|e| fail(&format!("the mock app: {e}")));
        st.remote.set_handler(dispatch::handler(dispatch::tauri_runner(app.handle().clone())));
        let signed = cloud::sign_in(&st, browser, Duration::from_secs(60)).unwrap_or_else(|e| fail(&format!("PC's sign-in: {e}")));
        if !signed.signed_in {
            fail("PC isn't signed in");
        }
        remote::set(&st, RemoteChange { on: Some(true), keep_awake: None }).unwrap_or_else(|e| fail(&format!("Use from other devices: {e}")));
        remote::start(&st);
        let id = st.db.device_id().to_ascii_lowercase();
        until("PC's doorbell connects", 30, || (st.remote.connected() && f.online(&id)).then_some(()));
        (st, app)
    }

    /// The web device: registered on the account (kind `web`), which PC trusts once Hersir Cloud tells it (HT-176:
    /// `device.added`, no pairing). Its fixture for the PWA, with PC's keys as `GET /devices` lists them.
    fn web_device(f: &FakeCloud, pc: &AppState) -> (String, Value) {
        let keys = DeviceKeys::generate().unwrap_or_else(|e| fail(&format!("the device's keys: {e}")));
        let device_id = uuid();
        let registered = Api::register(f.url(), &f.browser_token(&f.account().id), &NewDevice {
            device_id: device_id.clone(), name: DEVICE_NAME.into(), platform: "web".into(), app_version: env!("CARGO_PKG_VERSION").into(),
            sign_pub: keys.sign_pub_b64(), box_pub: keys.box_pub_b64(), kind: "web".into(),
        }).unwrap_or_else(|e| fail(&format!("the device's registration: {e}")));
        let api = Api::new(f.url(), &registered.device_token).unwrap_or_else(|e| fail(&format!("the device's API: {e}")));
        until("PC trusts the device", 30, || {
            remote::status(pc).devices.iter().any(|d| d.id.eq_ignore_ascii_case(&device_id)).then_some(())
        });
        // the device takes PC's keys from the account's list, as the PWA does
        let host_id = pc.db.device_id().to_ascii_lowercase();
        let listed = api.devices().unwrap_or_else(|e| fail(&format!("the account's devices: {e}")));
        let host = listed.into_iter().find(|d| d.id.eq_ignore_ascii_case(&host_id)).unwrap_or_else(|| fail("PC isn't on the account"));
        key32(&host.box_pub, "PC's box key");
        key32(&host.sign_pub, "PC's sign key");
        let fixture = json!({
            "deviceId": device_id,
            "token": registered.device_token,
            "server": f.url(),
            "boxSecret": b64(keys.box_secret().as_slice()),
            "boxPub": keys.box_pub_b64(),
            "hosts": [{ "hostId": host_id, "name": HOST_NAME, "boxPub": host.box_pub }],
        });
        (device_id, fixture)
    }

    /// A random UUID (version 4), in lowercase.
    fn uuid() -> String {
        let mut b = [0u8; 16];
        getrandom(&mut b);
        b[6] = (b[6] & 0x0f) | 0x40;
        b[8] = (b[8] & 0x3f) | 0x80;
        let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
        format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
    }

    fn getrandom(b: &mut [u8]) {
        let mut f = std::fs::File::open("/dev/urandom").unwrap_or_else(|e| fail(&format!("/dev/urandom: {e}")));
        f.read_exact(b).unwrap_or_else(|e| fail(&format!("/dev/urandom: {e}")));
    }

    fn sha256_hex(b: &[u8]) -> String {
        Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
    }

    /// PC's chats with its Chief, oldest first, with each message's files as PC stored them and as copied for the Chief.
    fn chats(pc: &AppState) -> Value {
        let mut threads = gizai_core::chat::list_threads(&pc.db).unwrap_or_default();
        threads.sort_by_key(|t| t.created_at);
        Value::Array(threads.into_iter().map(|t| {
            let messages = gizai_core::chat::messages(&pc.db, &t.id).unwrap_or_default();
            json!({
                "id": t.id,
                "title": t.title,
                "messages": messages.into_iter().map(|m| json!({
                    "role": m.role,
                    "text": m.body_md,
                    "files": m.files.iter().map(|f| {
                        let copy = std::fs::read(gizai_lib::chat::lead_file_path(pc, f)).ok();
                        json!({
                            "name": f.name, "mime": f.mime, "bytes": f.size_bytes, "sha256": f.sha256,
                            "copyBytes": copy.as_ref().map(Vec::len), "copySha256": copy.as_deref().map(sha256_hex),
                        })
                    }).collect::<Vec<_>>(),
                })).collect::<Vec<_>>(),
            })
        }).collect())
    }

    /// What the fake Claude Code was asked, in order (fake-calls.jsonl beside its MCP config).
    fn prompts(pc: &AppState) -> Value {
        let text = std::fs::read_to_string(pc.data_dir.join("chat/fake-calls.jsonl")).unwrap_or_default();
        Value::Array(text.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).map(|c| c["prompt"].clone()).collect())
    }

    /// The calls kept in chat `thread` for your OK (GA-102), oldest first, whatever became of them.
    fn kept_calls(pc: &AppState, thread: &str) -> Value {
        pc.db.read(|c| {
            let mut q = c.prepare("SELECT id, tool, args_json, status, result_md FROM pending_actions WHERE thread_id = ?1 ORDER BY created_at, rowid")?;
            let rows = q.query_map([thread], |r| Ok(json!({
                "id": r.get::<_, String>(0)?,
                "tool": r.get::<_, String>(1)?,
                "args": serde_json::from_str::<Value>(&r.get::<_, String>(2)?).unwrap_or(Value::Null),
                "status": r.get::<_, String>(3)?,
                "result": r.get::<_, Option<String>>(4)?,
            })))?.collect::<Result<Vec<_>, _>>()?;
            Ok(Value::Array(rows))
        }).unwrap_or_else(|e| json!({ "error": e.to_string() }))
    }

    struct Ready {
        cloud: String,
        host_id: String,
        device_id: String,
        fixture: PathBuf,
    }

    fn answer(stream: &mut TcpStream, status: &str, body: &Value) {
        let body = body.to_string();
        let head = format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\n\
            Cache-Control: no-store\r\nConnection: close\r\n\r\n", body.len());
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(body.as_bytes());
    }

    /// GA-397: what a test asks PC or the fake to do (`POST` on the control port), for the PWA's sign-in:
    /// - `/remove?device=<id>`: PC's Remove from account on that device (Settings → Use from other devices, HT-176);
    /// - `/revoke?device=<id>`: the account page removes that device, so its token answers 401;
    /// - HT-178: `/forget?device=<id>`: that device leaves the account as if it had never been on it;
    /// - HT-178: `/account?email=<address>`: another account (made when missing), with no computer on it;
    fn act(path: &str, query: &std::collections::HashMap<String, String>, f: &FakeCloud, pc: &AppState) -> Result<Value, String> {
        match path {
            // HT-10 QA: an earlier chat of yours with the Chief, titled "Earlier chat <word>", with your message and the
            // Chief's answer. The chat you write in (`main_chat`) is kept first, so this one is an earlier chat to read.
            "/earlier" => {
                let word = query.get("word").ok_or("?word=<a word> is needed")?;
                let main = gizai_lib::chat::main_chat(pc)?;
                let chief = gizai_core::team::chat_agent(&pc.db).map_err(|e| e.to_string())?.ok_or("PC has no Chief")?;
                let text = format!("Earlier chat {word}");
                let id = gizai_core::chat::create_thread(&pc.db, &pc.you_id, &chief.actor_id, &text).map_err(|e| e.to_string())?;
                for (role, author, body) in [("user", pc.you_id.as_str(), text.as_str()), ("agent", chief.actor_id.as_str(), "Here is the overview.")] {
                    gizai_core::chat::add_message(&pc.db, gizai_core::chat::NewMessage {
                        thread_id: id.clone(), role: role.into(), author_id: Some(author.into()), body_md: Some(body.into()), ..Default::default()
                    }).map_err(|e| e.to_string())?;
                }
                Ok(json!({ "id": id, "title": text, "main": main.id }))
            }
            // HT-10 QA: the Chief asks "Question <word>" in the chat `thread` (the one you write in without it), as its
            // ask_you tool would (HT-7): an item that waits for you, with the ready answer Yes.
            "/item" => {
                let word = query.get("word").ok_or("?word=<a word> is needed")?;
                let thread = match query.get("thread") {
                    Some(t) => t.clone(),
                    None => gizai_lib::chat::main_chat(pc)?.id,
                };
                let chief = gizai_core::team::chat_agent(&pc.db).map_err(|e| e.to_string())?.ok_or("PC has no Chief")?;
                let new = gizai_core::chat::NewItem {
                    title: format!("Question {word}"), kind: "question".into(), body_md: format!("Shall I go on with {word}?"),
                    answers: vec!["Yes".into()], ..Default::default()
                };
                let added = gizai_core::chat::add_item(&pc.db, &chief.actor_id, &thread, &new).map_err(|e| e.to_string())?;
                Ok(json!({ "id": added.item.id, "thread": thread }))
            }
            // HT-188 QA: PC's chats run on the fake whose answers leave background jobs (`JOB <id>` in a message starts one),
            // or on the usual one again (`on=false`, once no job runs: the jobs' process ends with the last one). `on=true`
            // answers with the time; given back as `since`, the main chat's messages from then on go, so the specs that
            // share that chat find it as it was.
            "/jobs" => {
                let on = query.get("on").map(String::as_str) != Some("false");
                let bin = if on { FAKE_JOBS } else { FAKE_CHAT };
                gizai_core::settings::set(&pc.db, "claude_bin", &bin.to_string()).map_err(|e| e.to_string())?;
                if let Some(since) = query.get("since").and_then(|s| s.parse::<i64>().ok()).filter(|_| !on) {
                    let main = gizai_lib::chat::main_chat(pc)?.id;
                    pc.db.write(None, |w| {
                        w.conn().execute("DELETE FROM chat_messages WHERE thread_id = ?1 AND created_at >= ?2", (&main, since))?;
                        Ok(())
                    }).map_err(|e| e.to_string())?;
                }
                Ok(json!({ "on": on, "since": gizai_core::ids::now_ms() }))
            }
            // HT-188 QA: the job `id` ends; with `wake`, the chat then gets an answer of its own about it, which does what
            // those words say ("SLOW 3", percent-decoded).
            "/end-job" => {
                let id = query.get("id").ok_or("?id=<a job's id> is needed")?;
                let how = param(query, "wake").map(|w| format!("wake {w}")).unwrap_or_default();
                // moved into place, so the fake never reads half of it
                let dir = pc.data_dir.join("chat");
                std::fs::write(dir.join("end-job.tmp"), how).map_err(|e| e.to_string())?;
                std::fs::rename(dir.join("end-job.tmp"), dir.join(format!("end-{id}"))).map_err(|e| e.to_string())?;
                Ok(json!({ "ended": id }))
            }
            // Every item that waits is dismissed: the specs share one chat, and a question a spec before this one left
            // open is in the sheet above a computer's text box, whose hint is then "Type your own answer".
            "/settle" => {
                let waiting = gizai_core::chat::waiting_items(&pc.db).map_err(|e| e.to_string())?;
                for item in &waiting {
                    gizai_core::chat::dismiss_item(&pc.db, &pc.you_id, &item.id).map_err(|e| e.to_string())?;
                }
                Ok(json!({ "dismissed": waiting.len() }))
            }
            "/remove" => {
                let id = query.get("device").ok_or("?device=<id> is needed")?;
                remote::account::remove(pc, id)?;
                Ok(json!({ "removed": id }))
            }
            "/revoke" => {
                let id = query.get("device").ok_or("?device=<id> is needed")?;
                f.remove_device(id, false);
                Ok(json!({ "revoked": id }))
            }
            // HT-178: another account, with no computer on it (made when missing): `{ id, email }`
            "/account" => {
                let email = param(query, "email").ok_or("?email=<address> is needed")?;
                let a = f.account_with_email(&email);
                Ok(json!({ "id": a.id, "email": a.email }))
            }
            // HT-178: a test's own computer leaves no row behind
            "/forget" => {
                let id = query.get("device").ok_or("?device=<id> is needed")?;
                f.forget_device(id);
                Ok(json!({ "forgotten": id }))
            }
            // HT-137: Teams on app.hersir.dev. Each value is percent-decoded.
            "/teams/workspace" => {
                let name = param(query, "name").ok_or("?name=<workspace name> is needed")?;
                let status = param(query, "status").unwrap_or_else(|| "active".into());
                let seats = param(query, "seats").and_then(|s| s.parse().ok()).unwrap_or(5);
                let owner = match param(query, "owner") {
                    Some(email) => f.account_with_email(&email),
                    None => f.account(),
                };
                let w = f.add_workspace_with(&owner.id, &name, &status, seats);
                Ok(json!({ "id": w.id, "memberId": w.member_id }))
            }
            "/teams/member" => {
                let (ws, email, role) = ws_email_role(query)?;
                let account = f.account_with_email(&email);
                let member_id = f.join(&ws, &account.id, &role, param(query, "name").as_deref());
                if member_id.is_empty() {
                    return Err(format!("There is no workspace {ws}."));
                }
                Ok(json!({ "memberId": member_id, "accountId": account.id }))
            }
            "/teams/role" => {
                let ws = param(query, "ws").ok_or("?ws=<workspace id> is needed")?;
                let role = param(query, "role").ok_or("?role=<role> is needed")?;
                let account = match param(query, "email") {
                    Some(email) => f.account_with_email(&email),
                    None => f.account(),
                };
                f.set_role(&ws, &account.id, &role);
                Ok(json!({ "accountId": account.id, "role": role }))
            }
            "/teams/invite" => {
                let (ws, email, role) = ws_email_role(query)?;
                let (id, token) = f.invite(&ws, &email, &role).ok_or("No such workspace, or it has no owner.")?;
                Ok(json!({ "id": id, "token": token, "link": format!("/invite#t={token}") }))
            }
            "/teams/expire-invite" => {
                let id = param(query, "id").ok_or("?id=<invite id> is needed")?;
                f.expire_invite(&id);
                Ok(json!({ "expired": id }))
            }
            "/teams/status" => {
                let ws = param(query, "ws").ok_or("?ws=<workspace id> is needed")?;
                let status = param(query, "status").ok_or("?status=none|active|past_due|read_only|lapsed is needed")?;
                f.set_workspace_plan(&ws, &status, param(query, "seats").and_then(|s| s.parse().ok()));
                Ok(json!({ "ws": ws, "status": status }))
            }
            "/teams/tamper" => {
                let ws = param(query, "ws").ok_or("?ws=<workspace id> is needed")?;
                let seq: i64 = param(query, "seq").and_then(|s| s.parse().ok()).ok_or("?seq=<event seq> is needed")?;
                f.tamper_audit_event(&ws, seq);
                Ok(json!({ "tampered": seq }))
            }
            // HT-186: what the server's scheduled commands do
            "/teams/sign-head" => {
                let ws = param(query, "ws").ok_or("?ws=<workspace id> is needed")?;
                f.sign_audit_head(&ws, param(query, "day").as_deref()).ok_or_else(|| format!("{ws} has no audit log."))
            }
            "/teams/prune-audit" => {
                let ws = param(query, "ws").ok_or("?ws=<workspace id> is needed")?;
                let seq: i64 = param(query, "seq").and_then(|s| s.parse().ok()).ok_or("?seq=<event seq> is needed")?;
                f.prune_audit(&ws, seq);
                Ok(json!({ "pruned": seq }))
            }
            "/teams/expire-claims" => {
                let ws = param(query, "ws").ok_or("?ws=<workspace id> is needed")?;
                Ok(json!({ "expired": f.expire_claims(&ws) }))
            }
            "/teams/plan" => {
                const DAY: i64 = 24 * 60 * 60 * 1000;
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
                let status = param(query, "status").unwrap_or_default();
                let plan = match status.as_str() {
                    "none" => fake::Plan::None,
                    "active" => fake::Plan::Active { valid_until: None },
                    "cancelled" => fake::Plan::Active { valid_until: Some(now + 13 * DAY) },
                    "past_due" => fake::Plan::PastDue,
                    "lapsed" => fake::Plan::Lapsed { valid_until: now - 18 * DAY, read_only_until: now + 42 * DAY },
                    _ => return Err("?status=none|active|cancelled|past_due|lapsed is needed".into()),
                };
                f.set_plan(&f.account().id, plan);
                Ok(json!({ "plan": status }))
            }
            // HT-138: the sharing computer
            "/teams/share" => share(f, query),
            "/teams/change" => {
                let ws = param(query, "ws").ok_or("?ws=<workspace id> is needed")?;
                let tbl = param(query, "tbl").ok_or("?tbl=<shared table> is needed")?;
                let row = param(query, "row").ok_or("?row=<row id> is needed")?;
                let op = param(query, "op").unwrap_or_else(|| "update".into());
                let cols: Option<Value> = match param(query, "cols") {
                    Some(c) => Some(serde_json::from_str(&c).map_err(|e| format!("?cols isn't JSON: {e}"))?),
                    None if op == "delete" => None,
                    None => return Err("?cols=<JSON object> is needed".into()),
                };
                let (api, device) = sharer(f, query, &ws)?;
                let change = ChangeOut { id: uuid(), tbl, row_id: row, op, cols, base_version: None };
                let answer = api.send_changes(&ws, &ChangesIn { device_id: device, sharing_version: sharing_version(), changes: vec![change] })
                    .map_err(|e| format!("The change wasn't sent: {e}"))?;
                Ok(serde_json::to_value(&answer).unwrap_or(Value::Null))
            }
            "/teams/unshare" => {
                let ws = param(query, "ws").ok_or("?ws=<workspace id> is needed")?;
                let project = param(query, "project").ok_or("?project=<project id> is needed")?;
                let (api, _) = sharer(f, query, &ws)?;
                api.unshare_project(&ws, &project).map_err(|e| format!("It wasn't stopped: {e}"))?;
                Ok(json!({ "unshared": project }))
            }
            // HT-178: the sharing computers leave their accounts, so the fixture's account has PC as its one computer
            // again (every computer of the account shows on app.hersir.dev); the next share registers one again
            "/teams/sharers/forget" => {
                let mut known = SHARERS.lock().unwrap_or_else(|e| e.into_inner());
                let gone: Vec<String> = known.drain(..).map(|(_, device, _)| device).collect();
                drop(known);
                for device in &gone {
                    f.forget_device(device);
                }
                Ok(json!({ "forgotten": gone }))
            }
            "/teams/ring" => {
                let on = param(query, "on").ok_or("?on=true|false is needed")? != "false";
                f.drop_events("ws.changed", !on);
                Ok(json!({ "ring": on }))
            }
            "/teams/forget" => {
                let ws = param(query, "ws").ok_or("?ws=<workspace id> is needed")?;
                let newest = f.workspace_changes(&ws).iter().filter_map(|c| c["seq"].as_i64()).max().unwrap_or(0);
                let seq = param(query, "seq").and_then(|s| s.parse().ok()).unwrap_or(newest);
                f.forget_changes(&ws, seq);
                Ok(json!({ "forgotten": seq }))
            }
            _ => Err(format!("No POST {path} here.")),
        }
    }

    /// HT-138: `sharing-schema.json`'s version, which the sharing computer's calls carry.
    fn sharing_version() -> u32 {
        gizai_core::sharing::SharingSchema::load().map(|s| s.version).unwrap_or(0)
    }

    /// HT-138: the sharing computers made so far: their account's id, device id and token.
    static SHARERS: std::sync::Mutex<Vec<(String, String, String)>> = std::sync::Mutex::new(Vec::new());

    /// HT-138: the sharing computer of the account with `?email=` (the fixture's account without it): a computer device
    /// registered once (until `/teams/sharers/forget`), which opens workspace `ws` here. Its API, and its device id.
    fn sharer(f: &FakeCloud, query: &std::collections::HashMap<String, String>, ws: &str) -> Result<(Api, String), String> {
        let account = match param(query, "email") {
            Some(email) => f.account_with_email(&email),
            None => f.account(),
        };
        let mut known = SHARERS.lock().unwrap_or_else(|e| e.into_inner());
        let (device, token) = match known.iter().find(|(a, _, _)| *a == account.id) {
            Some((_, d, t)) => (d.clone(), t.clone()),
            None => {
                let keys = DeviceKeys::generate().map_err(|e| format!("the sharing computer's keys: {e}"))?;
                let device = uuid();
                let registered = Api::register(f.url(), &f.browser_token(&account.id), &NewDevice {
                    device_id: device.clone(), name: "Sharing computer".into(), platform: "linux".into(), app_version: env!("CARGO_PKG_VERSION").into(),
                    sign_pub: keys.sign_pub_b64(), box_pub: keys.box_pub_b64(), kind: "desktop".into(),
                }).map_err(|e| format!("the sharing computer's registration: {e}"))?;
                known.push((account.id.clone(), device.clone(), registered.device_token.clone()));
                (device, registered.device_token)
            }
        };
        drop(known);
        let api = Api::new(f.url(), &token).map_err(|e| format!("the sharing computer's API: {e}"))?;
        api.open_workspace(ws, &device).map_err(|e| format!("The sharing computer can't open {ws}: {e}"))?;
        Ok((api, device))
    }

    /// HT-138: `POST /teams/share`: a project with its columns and three cards, shared with the workspace.
    fn share(f: &FakeCloud, query: &std::collections::HashMap<String, String>) -> Result<Value, String> {
        let ws = param(query, "ws").ok_or("?ws=<workspace id> is needed")?;
        let key = param(query, "key").ok_or("?key=<project key> is needed")?.to_uppercase();
        let name = param(query, "name").unwrap_or_else(|| format!("Project {key}"));
        let (api, _) = sharer(f, query, &ws)?;
        let me = api.workspaces().map_err(|e| format!("The sharing computer's workspaces: {e}"))?
            .into_iter().find(|w| w.id == ws).ok_or("The sharing computer's account isn't a member of that workspace.")?;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        let (project, team) = (uuid(), uuid());
        let columns: Vec<(&str, &str, String)> = [("To do", "ready"), ("In progress", "in_progress"), ("Review", "review"), ("Done", "done")]
            .into_iter().map(|(n, c)| (n, c, uuid())).collect();
        let col = |n: &str| columns.iter().find(|c| c.0 == n).map(|c| c.2.clone()).unwrap_or_default();
        let cards: Vec<(String, String, &str, &str)> = [("Sign-in page", "To do"), ("Board on the web", "In progress"), ("Release notes", "Done")]
            .into_iter().enumerate().map(|(i, (t, c))| (format!("{key}-{}", i + 1), uuid(), t, c)).collect();
        let mut rows = std::collections::BTreeMap::new();
        rows.insert("projects".to_string(), vec![json!({ "id": project, "name": name, "key": key, "color": "#3b82f6", "status": "active", "team_id": team })]);
        rows.insert("workflow_states".to_string(), columns.iter().enumerate().map(|(i, (n, c, id))| json!({
            "id": id, "team_id": team, "name": n, "category": c, "sort_key": format!("a{i}"),
            "next_state_id": columns.get(i + 1).map(|x| x.2.clone()),
        })).collect());
        rows.insert("tasks".to_string(), cards.iter().enumerate().map(|(i, (ident, id, title, c))| json!({
            "id": id, "project_id": project, "identifier": ident, "title": title, "description_md": format!("What {title} needs."),
            "state_id": col(c), "state_category": columns.iter().find(|x| x.0 == *c).map(|x| x.1), "sort_key": format!("a{i}"), "priority": 2,
            "assignee_actor_id": if i == 0 { Value::String(me.member_id.clone()) } else { Value::Null },
        })).collect());
        rows.insert("comments".to_string(), vec![json!({
            "id": uuid(), "task_id": cards[0].1, "author_actor_id": me.member_id, "body_md": "The form goes first, then the reset link.", "created_at": now - 60 * 60_000,
        })]);
        rows.insert("run_summaries".to_string(), vec![json!({
            "run_id": uuid(), "task_id": cards[1].1, "agent_name": "Frontend", "agent_role": "frontend", "member_id": me.member_id,
            "computer_name": "Sharing computer", "cli": "claude_code", "model": null, "started_at": now - 12 * 60_000, "ended_at": null,
            "status": "running", "outcome": null, "summary": null, "branch": format!("hersir/{}", cards[1].0.to_lowercase()),
        })]);
        api.share_project(&ws, &NewSharedProject { project_id: project.clone(), key: key.clone(), sharing_version: sharing_version(), rows })
            .map_err(|e| format!("{key} wasn't shared: {e}"))?;
        let columns: serde_json::Map<String, Value> = columns.iter().map(|(n, _, id)| (n.to_string(), json!(id))).collect();
        let cards: serde_json::Map<String, Value> = cards.iter().map(|(ident, id, _, _)| (ident.clone(), json!(id))).collect();
        Ok(json!({ "projectId": project, "teamId": team, "memberId": me.member_id, "columns": columns, "cards": cards }))
    }

    /// HT-137: a control parameter, percent-decoded (`+` is a space); None when it is missing or empty.
    fn param(query: &std::collections::HashMap<String, String>, name: &str) -> Option<String> {
        let raw = query.get(name)?;
        let bytes = raw.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut i = 0;
        let hex = |at: usize| bytes.get(at..at + 2).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        while i < bytes.len() {
            match (bytes[i], hex(i + 1)) {
                (b'+', _) => out.push(b' '),
                (b'%', Some(b)) => {
                    out.push(b);
                    i += 2;
                }
                (b, _) => out.push(b),
            }
            i += 1;
        }
        Some(String::from_utf8_lossy(&out).into_owned()).filter(|v| !v.is_empty())
    }

    /// HT-137: `?ws=…&email=…&role=…`, each needed.
    fn ws_email_role(query: &std::collections::HashMap<String, String>) -> Result<(String, String, String), String> {
        let ws = param(query, "ws").ok_or("?ws=<workspace id> is needed")?;
        let email = param(query, "email").ok_or("?email=<email address> is needed")?;
        let role = param(query, "role").ok_or("?role=owner|admin|member|viewer is needed")?;
        Ok((ws, email, role))
    }

    /// One request on the control port: its method and path, then its answer.
    fn control(mut stream: TcpStream, f: &FakeCloud, pc: &AppState, r: &Ready) {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") && head.len() < 16_384 {
            match stream.read(&mut byte) {
                Ok(1) => head.push(byte[0]),
                _ => return,
            }
        }
        let line = String::from_utf8_lossy(&head).lines().next().unwrap_or_default().to_string();
        let mut parts = line.split_whitespace();
        let (method, target) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
        let path = target.split('?').next().unwrap_or_default();
        if method == "OPTIONS" {
            let _ = stream.write_all(b"HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, POST\r\nConnection: close\r\n\r\n");
            return;
        }
        // GA-397's actions are POSTs. HT-18: GA-398's POST /mark went, as a chat carries no mark of a tool from outside Hersir
        // any more: that counts per answer, so only an answer that uses such a tool makes its calls wait.
        if method == "POST" {
            let params: std::collections::HashMap<String, String> = target.split_once('?').map(|(_, q)| q).unwrap_or_default().split('&')
                .filter_map(|p| p.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect();
            return match act(path, &params, f, pc) {
                Ok(body) => answer(&mut stream, "200 OK", &body),
                Err(why) => answer(&mut stream, "409 Conflict", &json!({ "message": why })),
            };
        }
        if method != "GET" && method != "POST" {
            return answer(&mut stream, "405 Method Not Allowed", &json!({ "message": "Only GET and POST." }));
        }
        // the one value a route takes, `?<name>=<value>` (ids and card identifiers: nothing to decode)
        let query = |name: &str| target.split_once('?').and_then(|(_, q)| q.split('&').find_map(|kv| kv.strip_prefix(name)?.strip_prefix('=')))
            .unwrap_or_default().to_string();
        let body = match path {
            "/signin" => json!({
                "clientId": fake::WEB_CLIENT_ID, "email": f.account().email, "password": fake::WEB_PASSWORD, "code": fake::WEB_CODE,
                "recoveryCode": fake::WEB_RECOVERY_CODE,
            }),
            // GA-400 QA: pushOn, what the phone's remote_push_set set (GA-399); HT-154: pushKinds, its switches per kind
            // (remote_push_kinds), their defaults until it set them
            "/devices" => Value::Array(remote::account::devices(pc).into_iter().map(|d| json!({
                "id": d.device_id, "name": d.name, "kind": d.kind, "scope": d.scope, "removedAt": d.removed_at, "pushOn": d.push_on,
                "pushKinds": remote::push::kinds(pc, &d.device_id),
            })).collect()),
            "/" | "/ready" => json!({ "ready": true, "cloud": r.cloud, "hostId": r.host_id, "deviceId": r.device_id, "fixture": r.fixture }),
            "/relayed" => Value::Array(f.relayed().into_iter().map(|x| json!({ "channel": x.channel, "from": x.from, "data": x.data })).collect()),
            "/received" => json!({ "bytes": b64(&f.received()) }),
            "/blobs" => Value::Array(f.relay_blobs().into_iter().map(|b| json!({
                "id": b.id, "from": b.from, "to": b.to, "bytes": b.bytes, "sent": b.sent, "deleted": b.deleted,
                "sealed": f.relay_blob_bytes(&b.id).map(|x| b64(&x)),
            })).collect()),
            "/calls" => Value::Array(f.calls().into_iter().map(|c| json!({ "method": c.method, "path": c.path, "status": c.status })).collect()),
            // HT-137: a workspace's invites (each with its token, link and state) and its audit log as stored, and the audit
            // key the fake signs heads with
            "/teams/invites" => Value::Array(f.workspace_invites(&query("ws"))),
            "/teams/audit" => Value::Array(f.workspace_audit(&query("ws"))),
            "/teams/audit-key" => json!({ "key": f.audit_key_b64() }),
            // HT-138: the workspace's change feed
            "/teams/feed" => Value::Array(f.workspace_changes(&query("ws"))),
            "/chat" => chats(pc),
            "/prompts" => prompts(pc),
            "/pending" => kept_calls(pc, &query("thread")),
            "/task" => match gizai_core::tasks::id_of(&pc.db, &query("id")).and_then(|id| gizai_core::tasks::get(&pc.db, &id)) {
                Ok(t) => json!({ "identifier": t.identifier, "title": t.title, "hold": t.hold, "holdKind": t.hold_kind }),
                Err(e) => return answer(&mut stream, "404 Not Found", &json!({ "message": e.to_string() })),
            },
            _ => return answer(&mut stream, "404 Not Found", &json!({ "message": format!("No {path} here.") })),
        };
        answer(&mut stream, "200 OK", &body);
    }

    pub fn main() {
        // HT-157: the Chief's chat in this harness hands a card to the Coordinator. The fake reads this; a Rust test's
        // process doesn't set it, so those tests still see the Chief call create_task and the host refuse it.
        // SAFETY: the first line of main, before this harness starts any thread
        unsafe { std::env::set_var("FAKE_HAND_CARDS", "1") };
        let a = args();
        // the control port first, so a second harness fails at once instead of after its setup; it answers once all is up
        let listener = TcpListener::bind(("127.0.0.1", a.control))
            .unwrap_or_else(|e| fail(&format!("127.0.0.1:{} can't be used: {e}", a.control)));
        if a.data.exists() {
            std::fs::remove_dir_all(&a.data).unwrap_or_else(|e| fail(&format!("{} can't be emptied: {e}", a.data.display())));
        }
        std::fs::create_dir_all(&a.data).unwrap_or_else(|e| fail(&format!("{}: {e}", a.data.display())));

        let f = FakeCloud::start_with(Options { port: a.cloud, entitlement_seed: None })
            .unwrap_or_else(|e| fail(&format!("the fake Hersir Cloud couldn't start: {e}")));
        let (pc, _app) = host(&f, &a.data);
        let host_id = pc.db.device_id().to_ascii_lowercase();
        let (device_id, fixture) = web_device(&f, &pc);
        if let Some(parent) = a.fixture.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).unwrap_or_else(|e| fail(&format!("{}: {e}", parent.display())));
        }
        std::fs::write(&a.fixture, serde_json::to_vec_pretty(&fixture).unwrap_or_default())
            .unwrap_or_else(|e| fail(&format!("{} can't be written: {e}", a.fixture.display())));

        let fixture_path = std::fs::canonicalize(&a.fixture).unwrap_or(a.fixture.clone());
        let ready = Ready { cloud: f.url().to_string(), host_id: host_id.clone(), device_id: device_id.clone(), fixture: fixture_path.clone() };
        println!("Fake Hersir Cloud at {}", f.url());
        println!("PC ({host_id}): its Chief answers through the fake Claude Code; Use from other devices is on.");
        println!("Browser ({device_id}), a web device of PC's account: {}", fixture_path.display());
        println!("  HERSIR_WEB_FIXTURE={} npm run web", fixture_path.display());
        println!("What the fake got: http://127.0.0.1:{}/relayed, /received, /blobs, /calls; PC's chats: /chat, /prompts", a.control);
        println!("Ready. Stop it with Ctrl+C.");
        let _ = std::io::stdout().flush();
        std::thread::scope(|s| {
            for stream in listener.incoming().flatten() {
                let (f, pc, ready) = (&f, &pc, &ready);
                s.spawn(move || control(stream, f, pc, ready));
            }
        });
    }
}
