// HT-160 QA: the sign-in without a browser that the UI test's Teams steps use (scripts/teams-cage.sh). A release build
// never reads HERSIR_CLOUD_URL, HERSIR_FAKE_KEYCHAIN or HERSIR_CLOUD_SIGN_IN_AS and always opens the browser to sign in;
// a debug build with HERSIR_CLOUD_URL and HERSIR_CLOUD_SIGN_IN_AS fetches the sign-in address itself with that email as
// login_hint, and the fake signs that account in. Against a Hersir Cloud that shows a sign-in page it fails at once.
use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::Duration;

use gizai_cloud_client::fake::FakeCloud;
use gizai_lib::cloud::{self, Config};

fn config(f: &FakeCloud) -> Config {
    Config { server: f.url().to_string(), client_id: cloud::CLIENT_ID.into(), entitlement_key: Some(f.entitlement_key()) }
}

/// The body of `pub fn <name>(` in `src`, up to its closing brace at the start of a line.
fn body<'a>(src: &'a str, name: &str) -> &'a str {
    let from = &src[src.find(&format!("pub fn {name}(")).unwrap_or_else(|| panic!("no pub fn {name}"))..];
    &from[..from.find("\n}\n").unwrap()]
}

#[test]
fn a_release_build_reads_no_variable_and_has_no_sign_in_without_a_browser() {
    // a release build: no variable is read, and Sign in opens the browser
    assert_eq!(cloud::sign_in_as_from_vars(false, |name| panic!("a release build read {name}")), None);
    // the source: sign_in_as reads the variables only under debug_assertions; its release arm is None and reads nothing
    let src = include_str!("../../src/cloud.rs").replace("\r\n", "\n");
    let as_ = body(&src, "sign_in_as");
    assert!(as_.contains("#[cfg(debug_assertions)]") && as_.contains("#[cfg(not(debug_assertions))]"), "{as_}");
    let release = &as_[as_.find("#[cfg(not(debug_assertions))]").unwrap()..];
    assert!(release.contains("None") && !release.contains("var") && !release.contains("sign_in_as_from_vars"), "{release}");
    // the window's Sign in takes the browser unless sign_in_as() names an email, and nothing else sets it
    let command = &src[src.find("pub async fn cloud_sign_in").unwrap()..];
    let command = &command[..command.find("\n}\n").unwrap()];
    assert!(command.contains("let without_browser = sign_in_as();") && command.contains("None => app.opener().open_url("), "{command}");
    assert_eq!(src.replace("pub fn sign_in_as()", "").matches("sign_in_as()").count(), 1, "sign_in_as() is called only by cloud_sign_in");
    // the fake keychain file: a release build never reads HERSIR_FAKE_KEYCHAIN
    let secrets = include_str!("../../../crates/gizai-agents/src/secrets.rs").replace("\r\n", "\n");
    let fake_file = body(&secrets, "fake_file");
    let release = &fake_file[fake_file.find("#[cfg(not(debug_assertions))]").expect("fake_file has a release arm")..];
    assert!(release.contains("None") && !release.contains("var"), "{release}");
}

#[test]
fn a_debug_build_signs_in_without_a_browser_only_with_both_variables_set() {
    let vars = |url: Option<&'static str>, email: Option<&'static str>| move |name: &str| match name {
        "HERSIR_CLOUD_URL" => url.map(String::from),
        "HERSIR_CLOUD_SIGN_IN_AS" => email.map(String::from),
        other => panic!("read {other}"),
    };
    assert_eq!(cloud::sign_in_as_from_vars(true, vars(Some("http://127.0.0.1:8787"), Some(" ben@example.com "))), Some("ben@example.com".into()));
    // not pointed at another Hersir Cloud: the browser, as always
    assert_eq!(cloud::sign_in_as_from_vars(true, vars(None, Some("ben@example.com"))), None);
    assert_eq!(cloud::sign_in_as_from_vars(true, vars(Some("  "), Some("ben@example.com"))), None);
    // no email, or an empty one: the browser
    assert_eq!(cloud::sign_in_as_from_vars(true, vars(Some("http://127.0.0.1:8787"), None)), None);
    assert_eq!(cloud::sign_in_as_from_vars(true, vars(Some("http://127.0.0.1:8787"), Some(""))), None);
}

#[test]
fn signing_in_with_fetch_sign_in_as_the_browser_signs_that_emails_account_in_on_the_fake() {
    let f = FakeCloud::start().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let st = gizai_lib::test_state(dir.path());
    st.cloud.set_config(config(&f));
    // as cloud_sign_in does with HERSIR_CLOUD_SIGN_IN_AS: the address fetched on a thread of its own
    let open = |url: &str| {
        let url = url.to_string();
        std::thread::spawn(move || cloud::fetch_sign_in(&url, "ben+qa@example.com").expect("the fake sends it straight back"));
        Ok(())
    };
    let s = cloud::sign_in(&st, open, Duration::from_secs(60)).expect("signed in");
    assert!(s.signed_in);
    assert_eq!(s.email.as_deref(), Some("ben+qa@example.com"), "the email went as login_hint, + and @ encoded");
    assert!(f.accounts().iter().any(|a| a.email == "ben+qa@example.com"));
}

#[test]
fn fetch_sign_in_fails_against_a_hersir_cloud_that_shows_a_sign_in_page() {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap();
    std::thread::spawn(move || {
        for mut s in l.incoming().flatten() {
            let mut buf = [0u8; 4096];
            let _ = s.read(&mut buf);
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 20\r\nConnection: close\r\n\r\n<form>Sign in</form>");
        }
    });
    let err = cloud::fetch_sign_in(&format!("http://{addr}/oauth/authorize?redirect_uri=http%3A%2F%2F127.0.0.1%3A9%2F"), "ben@example.com").unwrap_err();
    assert!(err.contains("without sending the browser back"), "{err}");
}
