//! HT-155 QA: a project's website (`gizai_core::site`), read against a local test server on 127.0.0.1, which only
//! `Guard::loopback_for_tests` (a debug build) lets a read reach.
//! - The address: http:// or https:// with a host, else "Use a website address that starts with http:// or https://."
//!   and nothing is saved; "" clears the address, what was read and the icon.
//! - Safety: the strict guard refuses this computer, private, link-local, CGNAT, unique local, multicast and unspecified
//!   addresses and `localhost`, also when an IPv6 address carries such an IPv4 one; the same rules hold after a redirect
//!   and for each icon; at most 3 redirects.
//! - Each error line word for word: the site didn't answer, sent no web page, has no icon, the page is too big, the
//!   address isn't allowed.
//! - The head: og:title before `<title>`, og:description before description, entities decoded, 300 characters at most;
//!   og:image kept as text and never fetched.
//! - The icon: the size nearest to 64 first, then /favicon.ico; an SVG is drawn (never kept as SVG, nothing it points to
//!   fetched); one that isn't an image or is over 256 KB is skipped; every icon kept is a 64 × 64 PNG data URL of at most
//!   16 KB.
use std::io::{Read, Write};
use std::net::{IpAddr, TcpListener};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use gizai_core::cloud_share::{self, OpenWorkspace};
use gizai_core::db::Db;
use gizai_core::model::*;
use gizai_core::sharing::SharingSchema;
use gizai_core::site::{self, Guard, SiteRead};
use gizai_core::{Error, projects, seed};

const NOT_HTTP: &str = "Use a website address that starts with http:// or https://.";
const DIDNT_ANSWER: &str = "The site didn't answer.";
const NO_PAGE: &str = "The site sent no web page.";
const NO_ICON: &str = "The site has no icon.";
const TOO_BIG: &str = "The page is too big to read.";
const NOT_ALLOWED: &str = "That address isn't allowed.";

// ---- the local test server ------------------------------------------------------------------------------------------

struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    delay: Duration,
}

fn reply(status: u16, ctype: &str, body: impl Into<Vec<u8>>) -> Reply {
    let headers = if ctype.is_empty() { vec![] } else { vec![("Content-Type".to_string(), ctype.to_string())] };
    Reply { status, headers, body: body.into(), delay: Duration::ZERO }
}
fn html(body: &str) -> Reply {
    reply(200, "text/html; charset=utf-8", body)
}
fn redirect(to: &str) -> Reply {
    Reply { status: 302, headers: vec![("Location".into(), to.into())], body: vec![], delay: Duration::ZERO }
}
fn not_found() -> Reply {
    reply(404, "text/plain", "no")
}

/// A server on 127.0.0.1 that answers each request with `route(path, port)`; `log` keeps each request's head.
struct Server {
    port: u16,
    log: Arc<Mutex<Vec<String>>>,
}

impl Server {
    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }
    fn paths(&self) -> Vec<String> {
        self.log.lock().unwrap().iter().map(|h| h.split_whitespace().nth(1).unwrap_or_default().to_string()).collect()
    }
}

fn serve(route: impl Fn(&str, u16) -> Reply + Send + Sync + 'static) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let log: Arc<Mutex<Vec<String>>> = Arc::default();
    let route = Arc::new(route);
    let kept = log.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let (route, log) = (route.clone(), kept.clone());
            std::thread::spawn(move || {
                let mut head = Vec::new();
                let mut b = [0u8; 1024];
                while !head.windows(4).any(|w| w == b"\r\n\r\n") && head.len() < 64 * 1024 {
                    match stream.read(&mut b) {
                        Ok(0) | Err(_) => return,
                        Ok(n) => head.extend_from_slice(&b[..n]),
                    }
                }
                let head = String::from_utf8_lossy(&head).to_string();
                let path = head.split_whitespace().nth(1).unwrap_or("/").to_string();
                log.lock().unwrap().push(head);
                let r = route(&path, port);
                std::thread::sleep(r.delay);
                let mut out = format!("HTTP/1.1 {} X\r\nContent-Length: {}\r\nConnection: close\r\n", r.status, r.body.len());
                for (k, v) in &r.headers {
                    out.push_str(&format!("{k}: {v}\r\n"));
                }
                out.push_str("\r\n");
                let _ = stream.write_all(out.as_bytes());
                let _ = stream.write_all(&r.body);
                let _ = stream.flush();
            });
        }
    });
    Server { port, log }
}

// ---- images -----------------------------------------------------------------------------------------------------------

fn png_of(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(w, h, image::Rgba(rgba));
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img).write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

fn ico_of(w: u32, rgba: [u8; 4]) -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(w, w, image::Rgba(rgba));
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img).write_to(&mut out, image::ImageFormat::Ico).unwrap();
    out.into_inner()
}

/// A kept icon: a PNG data URL of 64 × 64 of at most 16 KB, decoded.
fn kept_icon(icon: &str) -> image::RgbaImage {
    let b64 = icon.strip_prefix("data:image/png;base64,").unwrap_or_else(|| panic!("a PNG data URL: {}", &icon[..40.min(icon.len())]));
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).unwrap();
    assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"), "a PNG");
    assert!(bytes.len() <= 16 * 1024, "at most 16 KB: {}", bytes.len());
    let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).unwrap().to_rgba8();
    assert_eq!(img.dimensions(), (64, 64));
    img
}

fn read(url: &str) -> SiteRead {
    site::read(url, Guard::loopback_for_tests())
}

fn error_of(r: &SiteRead) -> Option<&str> {
    r.site.error.as_deref()
}

// ---- the address --------------------------------------------------------------------------------------------------------

#[test]
fn only_http_and_https_addresses_with_a_host_are_taken() {
    assert_eq!(site::check_url("https://hersir.dev").unwrap().as_deref(), Some("https://hersir.dev"));
    assert_eq!(site::check_url("  http://example.com/a?b=1  ").unwrap().as_deref(), Some("http://example.com/a?b=1"), "trimmed");
    assert_eq!(site::check_url("HTTPS://Example.com").unwrap().as_deref(), Some("HTTPS://Example.com"));
    assert_eq!(site::check_url("").unwrap(), None, "empty: no website");
    assert_eq!(site::check_url("   ").unwrap(), None);
    for bad in ["ftp://example.com", "javascript:alert(1)", "example.com", "www.example.com", "http://", "https://",
                "file:///etc/passwd", "data:text/html,hi", "mailto:a@b.c", "http:/example.com", "https://exa mple.com",
                "//example.com", "chrome://settings"] {
        match site::check_url(bad) {
            Err(Error::Invalid(m)) => assert_eq!(m, NOT_HTTP, "{bad}"),
            other => panic!("{bad} is refused, not {other:?}"),
        }
    }
}

// ---- safety ---------------------------------------------------------------------------------------------------------------

#[test]
fn the_strict_guard_refuses_this_computer_and_local_networks() {
    let strict = Guard::strict();
    let refused = [
        "127.0.0.1", "127.8.9.10", "10.0.0.1", "10.255.255.255", "172.16.0.1", "172.31.255.254", "192.168.0.1",
        "192.168.255.1", "169.254.169.254", "100.64.0.1", "100.127.255.254", "0.0.0.0", "0.1.2.3", "224.0.0.1",
        "239.255.255.250", "255.255.255.255", "::1", "::", "fe80::1", "febf::1", "fc00::1", "fd12:3456::1", "ff02::1",
        // IPv6 that carries a refused IPv4 address: mapped, compatible, NAT64, 6to4
        "::ffff:127.0.0.1", "::ffff:10.0.0.1", "::ffff:192.168.1.1", "::10.0.0.1", "64:ff9b::a00:1", "2002:c0a8:101::1",
    ];
    for ip in refused {
        assert!(!strict.allows(ip.parse::<IpAddr>().unwrap()), "{ip} is refused");
    }
    let allowed = ["8.8.8.8", "1.1.1.1", "172.15.255.255", "172.32.0.1", "100.63.255.255", "100.128.0.1", "192.167.1.1",
                   "169.253.1.1", "2606:4700::1111", "2a00:1450:4001::200e", "::ffff:8.8.8.8"];
    for ip in allowed {
        assert!(strict.allows(ip.parse::<IpAddr>().unwrap()), "{ip} is on the internet");
    }
    for name in ["localhost", "LOCALHOST", "localhost.", "api.localhost"] {
        assert!(!strict.allows_name(name), "{name} is refused");
    }
    assert!(strict.allows_name("example.com") && strict.allows_name("localhost.example.com"));
}

#[test]
fn the_app_reads_through_the_strict_guard_and_the_test_switch_only_adds_this_computer() {
    assert_eq!(Guard::default(), Guard::strict());
    // Without HERSIR_SITE_LOOPBACK=1 (not set in these tests), the app's guard is the strict one
    if std::env::var_os(site::LOOPBACK_VAR).is_none() {
        assert_eq!(Guard::from_env(), Guard::strict());
    }
    let tests = Guard::loopback_for_tests();
    for ip in ["127.0.0.1", "::1"] {
        assert!(tests.allows(ip.parse().unwrap()), "{ip}: the local test server");
    }
    assert!(tests.allows_name("localhost"));
    for ip in ["10.0.0.1", "172.16.0.1", "192.168.1.1", "169.254.169.254", "100.64.0.1", "fe80::1", "fc00::1", "::", "0.0.0.0"] {
        assert!(!tests.allows(ip.parse().unwrap()), "{ip}: every other rule stays for tests");
    }
}

#[test]
fn the_strict_guard_never_connects_to_this_computer() {
    let s = serve(|_, _| html("<html><head><title>Local</title></head></html>"));
    for url in [s.url("/"), format!("http://localhost:{}/", s.port), format!("http://[::1]:{}/", s.port),
                format!("http://[::ffff:127.0.0.1]:{}/", s.port)] {
        let r = site::read(&url, Guard::strict());
        assert_eq!(error_of(&r), Some(NOT_ALLOWED), "{url}");
        assert_eq!((r.site.title.as_deref(), r.icon.as_deref()), (None, None));
    }
    assert!(s.paths().is_empty(), "nothing reached the server: {:?}", s.paths());
}

#[test]
fn private_link_local_cgnat_and_ipv6_local_addresses_are_refused_before_anything_is_sent() {
    let started = Instant::now();
    for url in ["http://10.0.0.1/", "http://172.16.5.4/", "http://192.168.1.1/", "http://169.254.169.254/latest/meta-data/",
                "http://100.64.1.1/", "http://[fe80::1]/", "http://[fc00::1]/", "http://[fd00::1]/", "http://0.0.0.0/",
                "http://224.0.0.1/", "http://[::]/", "http://localhost/", "https://foo.localhost/"] {
        let r = site::read(url, Guard::strict());
        assert_eq!(error_of(&r), Some(NOT_ALLOWED), "{url}");
        assert_eq!(r.icon, None);
    }
    assert!(started.elapsed() < Duration::from_secs(3), "refused without connecting: {:?}", started.elapsed());
}

#[test]
fn a_redirect_to_a_refused_address_is_refused() {
    let s = serve(|path, _| match path {
        "/to-private" => redirect("http://192.168.1.1/"),
        "/to-metadata" => redirect("http://169.254.169.254/latest/meta-data/"),
        "/to-cgnat" => redirect("http://100.64.0.1/"),
        "/to-v6" => redirect("http://[fd00::1]/"),
        "/to-file" => redirect("file:///etc/passwd"),
        "/to-ftp" => redirect("ftp://example.com/"),
        _ => not_found(),
    });
    let started = Instant::now();
    for path in ["/to-private", "/to-metadata", "/to-cgnat", "/to-v6", "/to-file", "/to-ftp"] {
        let r = read(&s.url(path));
        assert_eq!(error_of(&r), Some(NOT_ALLOWED), "{path}");
        assert_eq!(r.icon, None);
    }
    assert!(started.elapsed() < Duration::from_secs(3), "refused without connecting: {:?}", started.elapsed());
}

#[test]
fn three_redirects_are_followed_and_a_fourth_stops() {
    let s = serve(|path, _| match path {
        "/a1" => redirect("/a2"),
        "/a2" => redirect("/a3"),
        "/a3" => redirect("/page"),
        "/b1" => redirect("/b2"),
        "/b2" => redirect("/b3"),
        "/b3" => redirect("/b4"),
        "/b4" => redirect("/page"),
        "/page" => html("<html><head><title>Arrived</title></head><body></body></html>"),
        _ => not_found(),
    });
    let r = read(&s.url("/a1"));
    assert_eq!(r.site.title.as_deref(), Some("Arrived"), "{:?}", r.site);
    assert_eq!(error_of(&r), Some(NO_ICON));

    s.log.lock().unwrap().clear();
    let r = read(&s.url("/b1"));
    assert_eq!(error_of(&r), Some(DIDNT_ANSWER), "4 redirects: {:?}", r.site);
    assert_eq!((r.site.title.as_deref(), r.icon.as_deref()), (None, None));
    assert_eq!(s.paths(), ["/b1", "/b2", "/b3", "/b4"], "the fourth redirect isn't followed");
}

#[test]
fn an_icon_on_a_refused_address_is_skipped() {
    let s = serve(|path, _| match path {
        "/" => html(r#"<html><head><title>Icons</title>
            <link rel="icon" href="http://10.0.0.1/a.png" sizes="64x64">
            <link rel="icon" href="http://169.254.169.254/b.png">
            <link rel="apple-touch-icon" href="http://[fe80::1]/c.png">
            <link rel="shortcut icon" href="/to-private.png">
            </head></html>"#),
        "/to-private.png" => redirect("http://192.168.0.1/d.png"),
        _ => not_found(),
    });
    let started = Instant::now();
    let r = read(&s.url("/"));
    assert_eq!(r.site.title.as_deref(), Some("Icons"));
    assert_eq!((error_of(&r), r.icon.as_deref()), (Some(NO_ICON), None));
    assert!(started.elapsed() < Duration::from_secs(3), "refused without connecting: {:?}", started.elapsed());
    assert_eq!(s.paths(), ["/", "/to-private.png", "/favicon.ico"]);
}

// ---- the error lines ----------------------------------------------------------------------------------------------------

#[test]
fn a_site_that_is_down_or_answers_with_an_error_didnt_answer() {
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = closed.local_addr().unwrap().port();
    drop(closed);
    let r = read(&format!("http://127.0.0.1:{port}/"));
    assert_eq!((error_of(&r), r.icon.as_deref()), (Some(DIDNT_ANSWER), None));
    assert!(r.site.fetched_at > 0);

    let s = serve(|path, _| match path {
        "/500" => reply(500, "text/html", "<html><head><title>Oops</title></head></html>"),
        "/404" => not_found(),
        "/nowhere" => Reply { status: 302, headers: vec![], body: vec![], delay: Duration::ZERO },
        _ => not_found(),
    });
    for path in ["/500", "/404", "/nowhere"] {
        let r = read(&s.url(path));
        assert_eq!(error_of(&r), Some(DIDNT_ANSWER), "{path}");
        assert_eq!(r.site.title, None, "{path}");
    }
}

#[test]
fn a_site_that_takes_too_long_stops_after_8_seconds() {
    let s = serve(|_, _| Reply { delay: Duration::from_secs(30), ..html("<html><head><title>Slow</title></head></html>") });
    let started = Instant::now();
    let r = read(&s.url("/"));
    let took = started.elapsed();
    assert_eq!(error_of(&r), Some(DIDNT_ANSWER));
    assert!(took >= Duration::from_secs(7) && took < Duration::from_secs(11), "8 seconds in all: {took:?}");
}

#[test]
fn an_answer_that_isnt_html_is_no_web_page() {
    let s = serve(|path, _| match path {
        "/json" => reply(200, "application/json", r#"{"title": "no"}"#),
        "/png" => reply(200, "image/png", png_of(8, 8, [1, 2, 3, 255])),
        "/text" => reply(200, "text/plain", "<html><head><title>Plain</title></head></html>"),
        "/none" => reply(200, "", "<html><head><title>No type</title></head></html>"),
        "/xhtml" => reply(200, "application/xhtml+xml", "<html><head><title>XHTML</title></head></html>"),
        _ => not_found(),
    });
    for path in ["/json", "/png", "/text", "/none"] {
        let r = read(&s.url(path));
        assert_eq!((error_of(&r), r.site.title.as_deref()), (Some(NO_PAGE), None), "{path}");
    }
    assert_eq!(read(&s.url("/xhtml")).site.title.as_deref(), Some("XHTML"));
}

#[test]
fn a_huge_page_is_too_big_to_read_and_a_huge_body_after_the_head_is_fine() {
    let huge = format!("<html><head><title>Huge</title>{}", "<meta name=x content=y>".repeat(60_000));
    assert!(huge.len() > 1024 * 1024);
    let body = format!("<html><head><title>Long body</title></head><body>{}</body></html>", "x".repeat(2 * 1024 * 1024));
    let s = serve(move |path, _| match path {
        "/huge" => html(&huge),
        "/body" => html(&body),
        _ => not_found(),
    });
    let r = read(&s.url("/huge"));
    assert_eq!((error_of(&r), r.site.title.as_deref(), r.icon.as_deref()), (Some(TOO_BIG), None, None));
    let r = read(&s.url("/body"));
    assert_eq!(r.site.title.as_deref(), Some("Long body"), "it stops at </head>");
    assert_eq!(error_of(&r), Some(NO_ICON));
}

#[test]
fn a_site_without_an_icon_keeps_what_its_page_said() {
    let s = serve(|path, _| match path {
        "/" => html("<html><head><title>No icon</title><meta name=description content='Plain'></head></html>"),
        _ => not_found(),
    });
    let r = read(&s.url("/"));
    assert_eq!((r.site.title.as_deref(), r.site.description.as_deref()), (Some("No icon"), Some("Plain")));
    assert_eq!((error_of(&r), r.icon.as_deref()), (Some(NO_ICON), None));
    assert_eq!(s.paths(), ["/", "/favicon.ico"]);
}

#[test]
fn an_icon_that_isnt_an_image_is_skipped() {
    let s = serve(|path, _| match path {
        "/" => html(r#"<html><head><title>Fake icons</title><link rel=icon href="/fake.png"><link rel=icon href="/page.ico"></head></html>"#),
        "/fake.png" => reply(200, "image/png", "this is not a png"),
        "/page.ico" => html("<html><head><title>Not an icon</title></head></html>"),
        "/favicon.ico" => reply(200, "image/x-icon", vec![0u8, 0, 1, 0, 1, 0, 9, 9]),
        _ => not_found(),
    });
    let r = read(&s.url("/"));
    assert_eq!((error_of(&r), r.icon.as_deref()), (Some(NO_ICON), None));
    assert_eq!(r.site.title.as_deref(), Some("Fake icons"));
    let mut tried = s.paths();
    tried.sort();
    assert_eq!(tried, ["/", "/fake.png", "/favicon.ico", "/page.ico"], "each candidate tried once");
}

// ---- the icon -------------------------------------------------------------------------------------------------------------

#[test]
fn an_svg_icon_is_drawn_as_a_64_px_png_and_nothing_it_points_to_is_fetched() {
    let s = serve(|path, port| match path {
        "/" => html(r#"<html><head><title>Vector</title><link rel="icon" type="image/svg+xml" href="/icon.svg"></head></html>"#),
        "/icon.svg" => reply(200, "image/svg+xml", format!(
            r##"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="32" height="32" viewBox="0 0 32 32">
                 <script>fetch('http://127.0.0.1:{port}/script')</script>
                 <rect width="32" height="32" fill="#ff0000"/>
                 <image x="0" y="0" width="8" height="8" href="http://127.0.0.1:{port}/evil.png"/>
                 <image x="8" y="0" width="8" height="8" xlink:href="file:///etc/passwd"/>
                 <use href="http://127.0.0.1:{port}/sprite.svg#a"/>
               </svg>"##)),
        _ => not_found(),
    });
    let r = read(&s.url("/"));
    assert_eq!(error_of(&r), None, "{:?}", r.site);
    let icon = r.icon.expect("the SVG drawn");
    assert!(!icon.contains("svg"), "never kept as SVG");
    let img = kept_icon(&icon);
    let middle = img.get_pixel(32, 40);
    assert_eq!((middle[0], middle[1], middle[2], middle[3]), (255, 0, 0, 255), "drawn red");
    assert_eq!(s.paths(), ["/", "/icon.svg"], "nothing the SVG names is fetched");
}

#[test]
fn an_svg_that_isnt_one_falls_through_to_the_next_candidate() {
    let s = serve(|path, _| match path {
        "/" => html(r#"<html><head><link rel="icon" href="/broken.svg" sizes="any"></head></html>"#),
        "/broken.svg" => reply(200, "image/svg+xml", "<svg xmlns='http://www.w3.org/2000/svg'><rect"),
        "/favicon.ico" => reply(200, "image/x-icon", ico_of(16, [0, 0, 255, 255])),
        _ => not_found(),
    });
    let r = read(&s.url("/"));
    assert_eq!(error_of(&r), None);
    let img = kept_icon(r.icon.as_deref().unwrap());
    assert_eq!(img.get_pixel(32, 32).0, [0, 0, 255, 255], "the ICO after the broken SVG");
}

#[test]
fn favicon_ico_is_the_last_candidate_and_is_drawn_again_as_png() {
    let s = serve(|path, _| match path {
        "/" => html("<html><head><title>Only ico</title></head></html>"),
        "/favicon.ico" => reply(200, "image/vnd.microsoft.icon", ico_of(32, [0, 128, 0, 255])),
        _ => not_found(),
    });
    let r = read(&s.url("/"));
    assert_eq!(error_of(&r), None);
    let img = kept_icon(r.icon.as_deref().unwrap());
    assert_eq!(img.get_pixel(10, 10).0, [0, 128, 0, 255]);
}

#[test]
fn the_icon_nearest_to_64_px_is_tried_first() {
    let s = serve(|path, _| match path {
        "/" => html(r#"<html><head>
            <link rel="icon" href="/i16.png" sizes="16x16">
            <link rel="apple-touch-icon" href="/apple.png" sizes="180x180">
            <link rel="icon" href="/i64.png" sizes="64x64">
            <link rel="shortcut icon" href="/i32.png" sizes="32x32">
            </head></html>"#),
        "/i16.png" => reply(200, "image/png", png_of(16, 16, [0, 255, 0, 255])),
        "/i32.png" => reply(200, "image/png", png_of(32, 32, [255, 255, 0, 255])),
        "/i64.png" => reply(200, "image/png", png_of(64, 64, [0, 0, 255, 255])),
        "/apple.png" => reply(200, "image/png", png_of(180, 180, [255, 0, 255, 255])),
        _ => not_found(),
    });
    let r = read(&s.url("/"));
    let img = kept_icon(r.icon.as_deref().unwrap());
    assert_eq!(img.get_pixel(5, 5).0, [0, 0, 255, 255], "the 64 px one");
    assert_eq!(s.paths(), ["/", "/i64.png"], "the first that works is kept");
}

#[test]
fn a_wide_or_large_icon_fits_the_square_and_a_noisy_one_stays_under_16_kb() {
    let mut noisy = image::RgbaImage::new(256, 256);
    let mut seed: u32 = 0x1234_5678;
    for p in noisy.pixels_mut() {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let b = seed.to_le_bytes();
        *p = image::Rgba([b[0], b[1], b[2], b[3] | 0x10]);
    }
    let mut buf = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(noisy).write_to(&mut buf, image::ImageFormat::Png).unwrap();
    let noisy = buf.into_inner();
    let s = serve(move |path, _| match path {
        "/wide" => html(r#"<html><head><link rel=icon href="/wide.png"></head></html>"#),
        "/noisy" => html(r#"<html><head><link rel=icon href="/noisy.png"></head></html>"#),
        "/wide.png" => reply(200, "image/png", png_of(200, 50, [9, 9, 9, 255])),
        "/noisy.png" => reply(200, "image/png", noisy.clone()),
        _ => not_found(),
    });
    let r = read(&s.url("/wide"));
    let img = kept_icon(r.icon.as_deref().unwrap());
    assert_eq!(img.get_pixel(32, 32).0, [9, 9, 9, 255], "the middle");
    assert_eq!(img.get_pixel(32, 0)[3], 0, "transparent above a wide icon");

    let r = read(&s.url("/noisy"));
    match r.icon.as_deref() {
        Some(icon) => {
            kept_icon(icon);
        }
        None => assert_eq!(error_of(&r), Some(NO_ICON)),
    }
}

#[test]
fn an_icon_over_256_kb_is_skipped() {
    let big = {
        let mut v = png_of(16, 16, [1, 2, 3, 255]);
        v.resize(300 * 1024, 0);
        v
    };
    let s = serve(move |path, _| match path {
        "/" => html(r#"<html><head><link rel=icon href="/big.png" sizes="64x64"></head></html>"#),
        "/big.png" => reply(200, "image/png", big.clone()),
        "/favicon.ico" => reply(200, "image/x-icon", ico_of(16, [200, 100, 50, 255])),
        _ => not_found(),
    });
    let r = read(&s.url("/"));
    let img = kept_icon(r.icon.as_deref().unwrap());
    assert_eq!(img.get_pixel(32, 32).0, [200, 100, 50, 255], "favicon.ico, after the big one");
}

// ---- the head -------------------------------------------------------------------------------------------------------------

#[test]
fn the_head_gives_its_texts_plain_decoded_and_cut_at_300_characters() {
    let long = "é".repeat(400);
    let s = serve(move |path, _| match path {
        "/og" => html(&format!(r#"<!doctype html><html><head>
            <title>The &lt;title&gt; tag</title>
            <meta name="description" content="Plain description">
            <meta property="og:title" content="  Tom &amp; Jerry&#39;s &quot;site&quot; &#x263A;  ">
            <meta property="og:description" content="{long}">
            <meta property="og:site_name" content="Hersir&nbsp;Site">
            <meta property="og:image" content="/og.png">
            </head><body><title>Not this</title></body></html>"#)),
        "/plain" => html("<html><head><TITLE>  Only\n  a   title </TITLE><META NAME=Description CONTENT=\"&lt;b&gt;bold&lt;/b&gt;\"></head></html>"),
        _ => not_found(),
    });
    let r = read(&s.url("/og"));
    assert_eq!(r.site.title.as_deref(), Some("Tom & Jerry's \"site\" ☺"), "og:title first, decoded, trimmed");
    let d = r.site.description.as_deref().unwrap();
    assert!(d.chars().count() <= 300 && d.chars().count() >= 299 && d.starts_with("ééé"), "og:description cut at 300: {}", d.chars().count());
    assert!(r.site.site_name.as_deref().unwrap().starts_with("Hersir") && r.site.site_name.as_deref().unwrap().ends_with("Site"));
    assert_eq!(r.site.image_url.as_deref(), Some(s.url("/og.png").as_str()), "og:image as an absolute address");
    assert!(!s.paths().contains(&"/og.png".to_string()), "og:image is never fetched: {:?}", s.paths());

    let r = read(&s.url("/plain"));
    assert_eq!(r.site.title.as_deref(), Some("Only a title"), "<title> when there is no og:title");
    assert_eq!(r.site.description.as_deref(), Some("<b>bold</b>"), "description when there is no og:description, as plain text");
    assert_eq!((r.site.site_name.as_deref(), r.site.image_url.as_deref()), (None, None));
}

#[test]
fn each_request_says_it_is_hersir() {
    let s = serve(|_, _| html("<html><head><title>UA</title></head></html>"));
    read(&s.url("/"));
    let heads = s.log.lock().unwrap().clone();
    assert!(!heads.is_empty());
    for h in heads {
        assert!(h.lines().any(|l| l.to_ascii_lowercase().starts_with("user-agent:") && l.ends_with("Hersir (+https://hersir.dev)")), "{h}");
    }
}

// ---- saving ---------------------------------------------------------------------------------------------------------------

fn input(name: &str, key: &str, website: Option<&str>) -> ProjectInput {
    ProjectInput { name: name.into(), key: key.into(), website_url: website.map(str::to_string), ..Default::default() }
}

#[test]
fn saving_checks_the_address_and_an_empty_one_clears_what_was_read() {
    let db = Db::open_in_memory().unwrap();
    let you = seed::ensure_seed(&db, "Jeffrey").unwrap().you_id;
    let before = projects::list(&db).unwrap().len();
    match projects::create(&db, &you, input("Bad", "BAD", Some("ftp://example.com"))) {
        Err(Error::Invalid(m)) => assert_eq!(m, NOT_HTTP),
        other => panic!("refused, not {other:?}"),
    }
    assert_eq!(projects::list(&db).unwrap().len(), before, "nothing saved");

    let id = projects::create(&db, &you, input("Kade", "KADE", Some("  https://kade.example/  "))).unwrap();
    let p = projects::get(&db, &id).unwrap();
    assert_eq!((p.website_url.as_deref(), p.site.as_ref(), p.site_icon.as_deref()), (Some("https://kade.example/"), None, None));
    assert_eq!(site::pending(&db, &id).unwrap(), Some(("https://kade.example/".to_string(), false)), "to read");

    // What a read gave is kept for that address
    let s = serve(|path, _| match path {
        "/" => html(r#"<html><head><title>Kade</title><link rel=icon href="/i.png"></head></html>"#),
        "/i.png" => reply(200, "image/png", png_of(32, 32, [10, 20, 30, 255])),
        _ => not_found(),
    });
    let got = read(&s.url("/"));
    assert!(got.icon.is_some());
    assert!(site::store(&db, &id, "https://kade.example/", &got).unwrap());
    let p = projects::get(&db, &id).unwrap();
    assert_eq!(p.site.as_ref().and_then(|s| s.title.as_deref()), Some("Kade"));
    kept_icon(p.site_icon.as_deref().unwrap());
    assert_eq!(site::pending(&db, &id).unwrap(), Some(("https://kade.example/".to_string(), true)), "read");
    // A read of an address the project no longer has is dropped
    assert!(!site::store(&db, &id, "https://old.example/", &got).unwrap());

    // A refused address changes nothing
    match projects::update(&db, &you, &id, input("Kade", "KADE", Some("javascript:alert(1)"))) {
        Err(Error::Invalid(m)) => assert_eq!(m, NOT_HTTP),
        other => panic!("refused, not {other:?}"),
    }
    let after = projects::get(&db, &id).unwrap();
    assert_eq!((after.website_url, after.site, after.site_icon), (p.website_url.clone(), p.site.clone(), p.site_icon.clone()));

    // Left out keeps it, the same address keeps what was read
    projects::update(&db, &you, &id, input("Kade 2", "KADE", None)).unwrap();
    projects::update(&db, &you, &id, input("Kade 2", "KADE", Some("https://kade.example/"))).unwrap();
    let same = projects::get(&db, &id).unwrap();
    assert_eq!((same.website_url, same.site, same.site_icon), (p.website_url.clone(), p.site.clone(), p.site_icon.clone()));

    // A new address clears what was read of the old one
    projects::update(&db, &you, &id, input("Kade 2", "KADE", Some("https://new.example/"))).unwrap();
    let new = projects::get(&db, &id).unwrap();
    assert_eq!((new.website_url.as_deref(), new.site, new.site_icon), (Some("https://new.example/"), None, None));
    assert!(site::store(&db, &id, "https://new.example/", &got).unwrap());

    // "" clears the address, what was read and the icon
    projects::update(&db, &you, &id, input("Kade 2", "KADE", Some(""))).unwrap();
    let cleared = projects::get(&db, &id).unwrap();
    assert_eq!((cleared.website_url, cleared.site, cleared.site_icon), (None, None, None));
    assert_eq!(site::pending(&db, &id).unwrap(), None);
    let raw: (Option<String>, Option<String>, Option<String>) = db.read(|c| Ok(c.query_row(
        "SELECT website_url, site_json, site_icon FROM projects WHERE id=?1", [&id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?)).unwrap();
    assert_eq!(raw, (None, None, None));
}

#[test]
fn the_website_and_what_was_read_stay_on_this_computer() {
    let db = Db::open_in_memory().unwrap();
    let you = seed::ensure_seed(&db, "Jeffrey").unwrap().you_id;
    let id = projects::create(&db, &you, input("Kade", "KADE", None)).unwrap();
    cloud_share::open_workspace(&db, &OpenWorkspace {
        id: "ws-1".into(), name: "Yotech".into(), role: "owner".into(), member_id: "m-you".into(), opened_at: 1, last_seq: 0,
        sharing_version: SharingSchema::load().unwrap().version as i64,
    }).unwrap();
    cloud_share::share_begin(&db, &id, "ws-1").unwrap();
    let sent: Vec<String> = cloud_share::waiting(&db, "ws-1", 10_000).unwrap().into_iter().map(|c| c.id).collect();
    cloud_share::sent(&db, &sent, 1).unwrap();

    projects::update(&db, &you, &id, input("Kade", "KADE", Some("https://kade.example/"))).unwrap();
    let s = serve(|_, _| html("<html><head><title>Kade</title></head></html>"));
    assert!(site::store(&db, &id, "https://kade.example/", &read(&s.url("/"))).unwrap());
    for c in cloud_share::waiting(&db, "ws-1", 10_000).unwrap() {
        let cols = c.cols.map(|v| v.to_string()).unwrap_or_default();
        for local in ["website_url", "site_json", "site_icon", "kade.example", "data:image"] {
            assert!(!cols.contains(local), "{local} went to the outbox: {cols}");
        }
    }
}
