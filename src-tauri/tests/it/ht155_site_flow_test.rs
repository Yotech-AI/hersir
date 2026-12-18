//! HT-155 QA, in the app: a project's website, read from a local test server on 127.0.0.1 (the test sets
//! `Guard::loopback_for_tests` on `st.sites`; the app's own guard is strict).
//! - Saving (the project form's save_project, the Chief's create_project and update_project) returns at once; shortly
//!   after, the project has `site` and `siteIcon`, and the screens hear `projects` changed.
//! - A site that is down or a refused address gives its line in `site.error`, never an error on save.
//! - Refresh (`refresh_project_site`) reads it again and returns the project with what it read.
//! - Hersir's tools: get_project and list_projects show `website_url` and `site` (title, description, site_name, error)
//!   but never the icon's data; create_project and update_project take `website_url`, refuse a non-http(s) one word for
//!   word with nothing changed, and "" clears the address, what was read and the icon.
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use gizai_core::model::*;
use gizai_core::site::Guard;
use gizai_core::{projects, team};
use gizai_lib::runs::Note;
use gizai_lib::{AppState, tools};
use serde_json::{Value, json};

const NOT_HTTP: &str = "Use a website address that starts with http:// or https://.";
const DIDNT_ANSWER: &str = "The site didn't answer.";
const NOT_ALLOWED: &str = "That address isn't allowed.";
const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/gizai-agents/tests/fake-claude.sh");

// ---- a local test server ------------------------------------------------------------------------------------------------

struct Server {
    port: u16,
    paths: Arc<Mutex<Vec<String>>>,
}

impl Server {
    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }
}

/// Answers each request with `route(path)`: (status, content type, body, delay).
fn serve(route: impl Fn(&str) -> (u16, &'static str, Vec<u8>, Duration) + Send + Sync + 'static) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let paths: Arc<Mutex<Vec<String>>> = Arc::default();
    let (route, log) = (Arc::new(route), paths.clone());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let (route, log) = (route.clone(), log.clone());
            std::thread::spawn(move || {
                let mut head = Vec::new();
                let mut b = [0u8; 1024];
                while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                    match stream.read(&mut b) {
                        Ok(0) | Err(_) => return,
                        Ok(n) => head.extend_from_slice(&b[..n]),
                    }
                }
                let path = String::from_utf8_lossy(&head).split_whitespace().nth(1).unwrap_or("/").to_string();
                log.lock().unwrap().push(path.clone());
                let (status, ctype, body, delay) = route(&path);
                std::thread::sleep(delay);
                let head = format!("HTTP/1.1 {status} X\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&body);
            });
        }
    });
    Server { port, paths }
}

fn png_of(w: u32, rgba: [u8; 4]) -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(w, w, image::Rgba(rgba));
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img).write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// A site whose page takes `delay` and says `title`, with a PNG icon.
fn site(title: &'static str, delay: Duration) -> Server {
    serve(move |path| match path {
        "/" => (200, "text/html", format!(r#"<html><head><title>{title}</title><meta name="description" content="About {title}">
                <meta property="og:site_name" content="{title} site"><link rel="icon" href="/icon.png"></head></html>"#).into_bytes(), delay),
        "/icon.png" => (200, "image/png", png_of(32, [20, 40, 60, 255]), Duration::ZERO),
        _ => (404, "text/plain", b"no".to_vec(), Duration::ZERO),
    })
}

// ---- the app ------------------------------------------------------------------------------------------------------------

struct T {
    st: AppState,
    lead: String,
    notes: Arc<Mutex<Vec<&'static str>>>,
    _dir: tempfile::TempDir,
}

fn setup(loopback: bool) -> T {
    let dir = tempfile::tempdir().unwrap();
    let mut st = gizai_lib::test_state(dir.path());
    let notes: Arc<Mutex<Vec<&'static str>>> = Arc::default();
    let kept = notes.clone();
    st.notify = Arc::new(move |n| {
        if let Note::RowsChanged(t) = n {
            kept.lock().unwrap().push(t);
        }
    });
    if loopback {
        st.sites.set_guard(Guard::loopback_for_tests());
    }
    gizai_core::settings::set(&st.db, "claude_bin", &FAKE.to_string()).unwrap();
    let team_id = team::list(&st.db).unwrap()[0].id.clone();
    let lead = team::add_agent(&st.db, &st.you_id, &team_id, AgentInput {
        name: "Team Lead".into(), role_key: "lead".into(), chat_enabled: Some(true), ..Default::default() }).unwrap();
    T { st, lead, notes, _dir: dir }
}

impl T {
    async fn call(&self, name: &str, args: Value) -> Result<Value, String> {
        tools::call(&self.st, &self.lead, name, args).await
    }
    async fn ok(&self, name: &str, args: Value) -> Value {
        self.call(name, args).await.unwrap_or_else(|e| panic!("{name} failed: {e}"))
    }
    fn project(&self, key: &str) -> Project {
        projects::list(&self.st.db).unwrap().into_iter().find(|p| p.key == key).unwrap()
    }
    /// The project once its read has ended (within 12 seconds).
    fn read_ended(&self, key: &str) -> Project {
        let until = Instant::now() + Duration::from_secs(12);
        loop {
            let p = self.project(key);
            if p.site.is_some() {
                return p;
            }
            assert!(Instant::now() < until, "the read of {key}'s website never ended");
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// A kept icon: a PNG data URL of 64 × 64 of at most 16 KB.
fn assert_icon(icon: &str) {
    let b64 = icon.strip_prefix("data:image/png;base64,").expect("a PNG data URL");
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).unwrap();
    assert!(bytes.len() <= 16 * 1024);
    let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).unwrap();
    assert_eq!((img.width(), img.height()), (64, 64));
}

// ---- saving ---------------------------------------------------------------------------------------------------------------

#[tokio::test]
async fn saving_returns_at_once_and_the_site_and_icon_follow_with_a_change_event() {
    let t = setup(true);
    let s = site("Kade", Duration::from_secs(4));

    // The Chief's create_project
    let started = Instant::now();
    let r = t.ok("create_project", json!({"name": "Kade portal", "key": "KADE", "website_url": s.url("/")})).await;
    assert!(started.elapsed() < Duration::from_secs(3), "the save didn't wait for the read: {:?}", started.elapsed());
    assert_eq!(r["project"]["website_url"], s.url("/"));
    assert_eq!(t.project("KADE").site, None, "not read yet");
    t.notes.lock().unwrap().clear();
    let p = t.read_ended("KADE");
    let got = p.site.unwrap();
    assert_eq!((got.title.as_deref(), got.description.as_deref(), got.site_name.as_deref(), got.error.as_deref()),
               (Some("Kade"), Some("About Kade"), Some("Kade site"), None));
    assert_icon(p.site_icon.as_deref().unwrap());
    let until = Instant::now() + Duration::from_secs(2);
    while !t.notes.lock().unwrap().contains(&"projects") && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(t.notes.lock().unwrap().contains(&"projects"), "the screens hear projects changed after the read");

    // The project form's save_project: an update (runs::update_project) and then site::after_save, as the command does
    let other = site("Other", Duration::from_secs(4));
    let id = p.id.clone();
    let started = Instant::now();
    gizai_lib::runs::update_project(&t.st, &t.st.you_id, &id, ProjectInput {
        name: "Kade portal".into(), key: "KADE".into(), website_url: Some(other.url("/")), ..Default::default() }).unwrap();
    gizai_lib::site::after_save(&t.st, &id);
    assert!(started.elapsed() < Duration::from_secs(3), "the save didn't wait for the read: {:?}", started.elapsed());
    let now = t.project("KADE");
    assert_eq!((now.website_url.as_deref(), now.site.as_ref(), now.site_icon.as_deref()), (Some(other.url("/").as_str()), None, None),
               "a new address clears what was read of the old one");
    let p = t.read_ended("KADE");
    assert_eq!(p.site.unwrap().title.as_deref(), Some("Other"));

    // Saving again without a new address reads nothing again
    let before = other.paths.lock().unwrap().len();
    gizai_lib::runs::update_project(&t.st, &t.st.you_id, &id, ProjectInput {
        name: "Kade portal 2".into(), key: "KADE".into(), website_url: None, ..Default::default() }).unwrap();
    gizai_lib::site::after_save(&t.st, &id);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(other.paths.lock().unwrap().len(), before, "nothing read again");
}

#[tokio::test]
async fn a_site_that_is_down_or_refused_gives_its_line_and_saving_still_works() {
    let t = setup(true);
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = closed.local_addr().unwrap().port();
    drop(closed);
    t.ok("create_project", json!({"name": "Down", "key": "DOWN", "website_url": format!("http://127.0.0.1:{port}/")})).await;
    let p = t.read_ended("DOWN");
    assert_eq!((p.site.unwrap().error.as_deref(), p.site_icon), (Some(DIDNT_ANSWER), None));

    t.ok("create_project", json!({"name": "Inside", "key": "INSIDE", "website_url": "http://192.168.1.1/"})).await;
    let p = t.read_ended("INSIDE");
    assert_eq!((p.site.unwrap().error.as_deref(), p.site_icon), (Some(NOT_ALLOWED), None));
}

#[tokio::test]
async fn the_app_reads_through_the_strict_guard() {
    if std::env::var_os(gizai_core::site::LOOPBACK_VAR).is_some() {
        return; // a QA run against a local server set it on purpose
    }
    let t = setup(false);
    assert_eq!(t.st.sites.guard(), Guard::strict());
    let s = site("Local", Duration::ZERO);
    t.ok("create_project", json!({"name": "Local", "key": "LOCAL", "website_url": s.url("/")})).await;
    let p = t.read_ended("LOCAL");
    assert_eq!(p.site.unwrap().error.as_deref(), Some(NOT_ALLOWED));
    assert!(s.paths.lock().unwrap().is_empty(), "nothing on this computer was read");
}

// ---- Refresh --------------------------------------------------------------------------------------------------------------

#[tokio::test]
async fn refresh_reads_the_site_again_and_returns_the_project_with_it() {
    let t = setup(true);
    let count = Arc::new(Mutex::new(0u32));
    let seen = count.clone();
    let s = serve(move |path| match path {
        "/" => {
            let mut n = seen.lock().unwrap();
            *n += 1;
            (200, "text/html", format!("<html><head><title>Read {n}</title></head></html>").into_bytes(), Duration::ZERO)
        }
        "/favicon.ico" => (200, "image/png", png_of(16, [1, 2, 3, 255]), Duration::ZERO),
        _ => (404, "text/plain", vec![], Duration::ZERO),
    });
    t.ok("create_project", json!({"name": "Fresh", "key": "FRESH", "website_url": s.url("/")})).await;
    let p = t.read_ended("FRESH");
    assert_eq!(p.site.as_ref().unwrap().title.as_deref(), Some("Read 1"));

    let fresh = gizai_lib::site::refresh(&t.st, &p.id).unwrap();
    assert_eq!(fresh.site.as_ref().unwrap().title.as_deref(), Some("Read 2"), "read again");
    assert_icon(fresh.site_icon.as_deref().unwrap());
    assert!(fresh.site.as_ref().unwrap().fetched_at >= p.site.as_ref().unwrap().fetched_at);
    assert_eq!(t.project("FRESH").site, fresh.site, "and kept");

    // A project without a website comes back as it is
    let plain = projects::create(&t.st.db, &t.st.you_id, ProjectInput { name: "Plain".into(), key: "PLAIN".into(), ..Default::default() }).unwrap();
    let back = gizai_lib::site::refresh(&t.st, &plain).unwrap();
    assert_eq!((back.website_url, back.site, back.site_icon), (None, None, None));
}

// ---- Hersir's tools -------------------------------------------------------------------------------------------------------

#[tokio::test]
async fn the_tools_show_and_take_the_website_and_never_the_icon() {
    let t = setup(true);
    let s = site("Tools", Duration::ZERO);
    t.ok("create_project", json!({"name": "Tools", "key": "TOOLS", "website_url": format!("  {}  ", s.url("/"))})).await;
    let p = t.read_ended("TOOLS");
    assert!(p.site_icon.is_some(), "an icon was kept");

    let got = t.ok("get_project", json!({"project": "TOOLS"})).await;
    let text = got.to_string();
    assert!(!text.contains("data:image") && !text.contains("base64") && !text.contains("site_icon"), "never the icon: {text}");
    let shown = got.as_object().unwrap().values().find(|v| v.get("website_url").is_some()).unwrap_or(&got);
    assert_eq!(shown["website_url"], s.url("/"), "trimmed: {got}");
    assert_eq!(shown["site"], json!({"title": "Tools", "description": "About Tools", "site_name": "Tools site", "error": null}));

    let list = t.ok("list_projects", json!({})).await;
    assert!(!list.to_string().contains("data:image"), "never the icon");
    let row = list["projects"].as_array().unwrap().iter().find(|p| p["key"] == "TOOLS").unwrap();
    assert_eq!((row["website_url"].clone(), row["site"]["title"].clone(), row["site"]["error"].clone()),
               (json!(s.url("/")), json!("Tools"), Value::Null));

    // A non-http(s) address is refused word for word, and nothing changes
    for bad in ["ftp://example.com", "javascript:alert(1)", "example.com"] {
        let e = t.call("update_project", json!({"project": "TOOLS", "website_url": bad, "name": "Renamed"})).await.unwrap_err();
        assert_eq!(e, NOT_HTTP, "{bad}");
        let e = t.call("create_project", json!({"name": "Bad", "website_url": bad})).await.unwrap_err();
        assert_eq!(e, NOT_HTTP, "{bad}");
    }
    let same = t.project("TOOLS");
    assert_eq!((same.name.as_str(), same.website_url.as_deref(), same.site.is_some()), ("Tools", Some(s.url("/").as_str()), true));
    assert!(projects::list(&t.st.db).unwrap().iter().all(|p| p.name != "Bad"), "no project made");

    // update_project takes a new address, and "" clears the address, what was read and the icon
    let other = site("Moved", Duration::ZERO);
    let r = t.ok("update_project", json!({"project": "TOOLS", "website_url": other.url("/")})).await;
    assert_eq!(r["project"]["website_url"], other.url("/"));
    assert_eq!(t.read_ended("TOOLS").site.unwrap().title.as_deref(), Some("Moved"));
    let r = t.ok("update_project", json!({"project": "TOOLS", "website_url": ""})).await;
    assert_eq!(r["project"]["website_url"], Value::Null);
    let cleared = t.project("TOOLS");
    assert_eq!((cleared.website_url, cleared.site, cleared.site_icon), (None, None, None));
    let got = t.ok("get_project", json!({"project": "TOOLS"})).await;
    let shown = got.as_object().unwrap().values().find(|v| v.get("website_url").is_some()).unwrap_or(&got);
    assert_eq!((shown["website_url"].clone(), shown["site"].clone()), (Value::Null, Value::Null));
}

#[test]
fn the_project_tools_offer_website_url() {
    let cat = tools::catalog();
    for name in ["create_project", "update_project"] {
        let t = cat.iter().find(|t| t.name == name).unwrap();
        let p = &t.input_schema["properties"]["website_url"];
        assert_eq!(p["type"], "string", "{name}");
        assert!(p["description"].as_str().unwrap().contains("http:// or https://"), "{name}");
    }
}
