//! HT-160 QA: what the UI test's Teams steps count on in the fake Hersir Cloud (`scripts/teams-cage.sh`).
//!
//! - `/oauth/authorize`'s `login_hint` signs in the account with that email, made when there is none, so two Hersirs
//!   signing in to one fake each get their own account; without it, the one `sign_in_as` picked, as before.
//! - `fake::browse_back` plays a browser that must be sent straight back to Hersir: a page of its own, or a redirect
//!   elsewhere, is an error (a sign-in without a browser fails at once against a Hersir Cloud that shows a sign-in page).
//! - The control endpoint (`fake::control`): its workspace calls, `/fail` for one account's computers only, and its
//!   refusals (400, 404, 405), over HTTP on a port of its own.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::time::Duration;

use gizai_agents::oauth;
use gizai_cloud_client::api::Api;
use gizai_cloud_client::fake::{self, FakeCloud, control};
use serde_json::Value;

use crate::common::{device_id, new_device};

/// Signs in to `fake` as the app does, the browser being `browse_back` with `login_hint=<email>` when one is given; the
/// device token of a computer registered with the browser's token, and its account's email.
fn sign_in(fake: &FakeCloud, hint: Option<&str>) -> (String, String) {
    let d = oauth::discover(&format!("{}/api", fake.url()), None).expect("discovery");
    let pending = oauth::begin(&d, Some("hersir-desktop")).expect("begin");
    let url = match hint {
        Some(email) => format!("{}&login_hint={}", pending.authorize_url, email.replace('@', "%40")),
        None => pending.authorize_url.clone(),
    };
    let waiting = std::thread::spawn(move || oauth::finish(pending, Duration::from_secs(60)));
    let page = fake::browse_back(&url).expect("sent straight back to Hersir");
    assert!(page.contains("signed in"), "{page}");
    let saved = waiting.join().unwrap().expect("the code exchanged for tokens");
    let registered = Api::register(fake.url(), &saved.access_token, &new_device(&device_id(), "Laptop")).unwrap();
    (registered.device_token, registered.account.email)
}

fn q(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

#[test]
fn login_hint_signs_in_that_emails_account_and_makes_it_when_there_is_none() {
    let fake = FakeCloud::start().unwrap();
    let before = fake.accounts().len();
    let (_, ana) = sign_in(&fake, Some("ana@example.com"));
    assert_eq!(ana, "ana@example.com");
    assert_eq!(fake.accounts().len(), before + 1, "Ana's account is made");
    let (_, ben) = sign_in(&fake, Some("ben@example.com"));
    assert_eq!(ben, "ben@example.com");
    // the same email again: the same account, none made; case doesn't count
    let (_, again) = sign_in(&fake, Some("ANA@example.com"));
    assert_eq!(again, "ana@example.com");
    assert_eq!(fake.accounts().len(), before + 2);
    // without login_hint: the account sign_in_as picked, as before
    let (_, plain) = sign_in(&fake, None);
    assert_eq!(plain, fake::EMAIL);
}

/// A server on 127.0.0.1 that answers every request with `answer` (a whole HTTP response); its address.
fn answering(answer: &'static str) -> String {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap();
    std::thread::spawn(move || {
        for mut s in l.incoming().flatten() {
            let mut buf = [0u8; 4096];
            let _ = s.read(&mut buf);
            let _ = s.write_all(answer.as_bytes());
        }
    });
    format!("http://{addr}")
}

#[test]
fn browse_back_refuses_a_sign_in_page_and_a_redirect_that_doesnt_go_back_to_hersir() {
    let page = answering("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 20\r\nConnection: close\r\n\r\n<form>Sign in</form>");
    let err = fake::browse_back(&format!("{page}/oauth/authorize?redirect_uri=http%3A%2F%2F127.0.0.1%3A9%2Fcallback")).unwrap_err();
    assert!(err.contains("without sending the browser back"), "{err}");
    let elsewhere = answering("HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:9/login\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    let err = fake::browse_back(&format!("{elsewhere}/oauth/authorize?redirect_uri=http%3A%2F%2F127.0.0.1%3A9%2Fcallback")).unwrap_err();
    assert!(err.contains("not back to Hersir"), "{err}");
}

#[test]
fn the_control_endpoint_sets_up_a_workspace_and_its_members_and_reads_them() {
    let fake = FakeCloud::start().unwrap();
    let w = control::answer(&fake, "POST", "/teams/workspace", &q(&[("name", "Yotech"), ("owner", "ana@example.com"), ("owner_name", "Ana")])).unwrap();
    let ws = w["id"].as_str().unwrap().to_string();
    control::answer(&fake, "POST", "/teams/member", &q(&[("ws", &ws), ("email", "ben@example.com"), ("role", "member"), ("name", "Ben")])).unwrap();
    control::answer(&fake, "POST", "/teams/member", &q(&[("ws", &ws), ("email", "vera@example.com"), ("role", "viewer")])).unwrap();
    let members = control::answer(&fake, "GET", "/teams/members", &q(&[("ws", &ws)])).unwrap();
    let who: Vec<(String, String, String)> = members.as_array().unwrap().iter()
        .map(|m| (m["email"].as_str().unwrap().into(), m["role"].as_str().unwrap().into(), m["name"].as_str().unwrap_or_default().into())).collect();
    assert!(who.contains(&("ana@example.com".into(), "owner".into(), "Ana".into())), "{who:?}");
    assert!(who.contains(&("ben@example.com".into(), "member".into(), "Ben".into())), "{who:?}");
    assert!(who.iter().any(|(e, r, _)| e == "vera@example.com" && r == "viewer"), "{who:?}");
    // Ben made a viewer
    control::answer(&fake, "POST", "/teams/role", &q(&[("ws", &ws), ("email", "ben@example.com"), ("role", "viewer")])).unwrap();
    let members = control::answer(&fake, "GET", "/teams/members", &q(&[("ws", &ws)])).unwrap();
    assert!(members.as_array().unwrap().iter().any(|m| m["email"] == "ben@example.com" && m["role"] == "viewer"), "{members}");
    // the workspace in the list and in GET /; nobody holds a claim yet
    let list = control::answer(&fake, "GET", "/teams/workspaces", &q(&[])).unwrap();
    assert!(list.as_array().unwrap().iter().any(|x| x["id"] == ws.as_str() && x["name"] == "Yotech"), "{list}");
    let root = control::answer(&fake, "GET", "/", &q(&[])).unwrap();
    assert_eq!(root["url"], fake.url());
    assert!(root["reverb"].as_str().unwrap().starts_with("ws://127.0.0.1:"), "{root}");
    assert!(root["accounts"].as_array().unwrap().iter().any(|a| a["email"] == "ben@example.com"), "{root}");
    assert_eq!(control::answer(&fake, "GET", "/teams/claims", &q(&[("ws", &ws)])).unwrap(), Value::Array(vec![]));
}

#[test]
fn fail_with_an_email_refuses_only_that_accounts_next_call_once() {
    let fake = FakeCloud::start().unwrap();
    let (ana, _) = sign_in(&fake, Some("ana@example.com"));
    let (ben, _) = sign_in(&fake, Some("ben@example.com"));
    let answer = control::answer(&fake, "POST", "/fail", &q(&[("method", "get"), ("path", "/devices"), ("status", "403"), ("code", "role"),
        ("message", "You can only view Yotech's projects."), ("email", "ben@example.com")])).unwrap();
    assert_eq!(answer["method"], "GET");
    assert_eq!(answer["account"]["email"], "ben@example.com");
    let ana = Api::new(fake.url(), &ana).unwrap();
    let ben = Api::new(fake.url(), &ben).unwrap();
    assert!(ana.devices().is_ok(), "Ana's call isn't the one refused");
    let err = ben.devices().unwrap_err().to_string();
    assert!(err.contains("You can only view Yotech's projects.") || err.contains("403"), "{err}");
    assert!(ben.devices().is_ok(), "only once");
    let calls = control::answer(&fake, "GET", "/calls", &q(&[])).unwrap();
    assert!(calls.as_array().unwrap().iter().any(|c| c["status"] == 403 && c["path"].as_str().unwrap().ends_with("/devices")), "{calls}");
}

#[test]
fn the_control_endpoint_refuses_a_missing_value_an_unknown_workspace_the_wrong_method_and_an_unknown_path() {
    let fake = FakeCloud::start().unwrap();
    let refused = |method: &str, path: &str, query: &[(&str, &str)]| control::answer(&fake, method, path, &q(query)).unwrap_err();
    let (status, message) = refused("POST", "/teams/workspace", &[("owner", "ana@example.com")]);
    assert_eq!((status, message.as_str()), (400, "?name=<workspace name> is needed"));
    assert_eq!(refused("GET", "/teams/members", &[("ws", "nope")]), (404, "There is no workspace nope.".to_string()));
    let w = control::answer(&fake, "POST", "/teams/workspace", &q(&[("name", "Yotech"), ("owner", "ana@example.com")])).unwrap();
    let ws = w["id"].as_str().unwrap();
    assert_eq!(refused("POST", "/teams/role", &[("ws", ws), ("email", "ana@example.com"), ("role", "boss")]).0, 400);
    assert_eq!(refused("POST", "/fail", &[("method", "GET"), ("path", "/devices"), ("status", "four")]).0, 400);
    assert_eq!(refused("POST", "/teams/members", &[("ws", ws)]), (405, "/teams/members takes GET.".to_string()));
    assert_eq!(refused("GET", "/teams/role", &[]), (405, "/teams/role takes POST.".to_string()));
    assert_eq!(refused("GET", "/nothing", &[]), (404, "No /nothing here.".to_string()));
}

#[test]
fn the_control_endpoint_answers_over_http_on_a_port_of_its_own() {
    let fake = Arc::new(FakeCloud::start().unwrap());
    let addr = control::serve(fake.clone(), 0).unwrap();
    assert_ne!(format!("http://{addr}"), fake.url(), "a port of its own");
    let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).proxy(None).build().into();
    let mut made = agent.post(&format!("http://{addr}/teams/workspace?name=Yotech&owner=ana%40example.com&owner_name=Ana")).send_empty().unwrap();
    assert_eq!(made.status().as_u16(), 200);
    let made: Value = serde_json::from_str(&made.body_mut().read_to_string().unwrap()).unwrap();
    let ws = made["id"].as_str().unwrap();
    let mut members = agent.get(&format!("http://{addr}/teams/members?ws={ws}")).call().unwrap();
    let members: Value = serde_json::from_str(&members.body_mut().read_to_string().unwrap()).unwrap();
    assert_eq!(members[0]["email"], "ana@example.com");
    assert_eq!(members[0]["name"], "Ana");
    let mut missing = agent.get(&format!("http://{addr}/teams/members?ws=nope")).call().unwrap();
    assert_eq!(missing.status().as_u16(), 404);
    let body: Value = serde_json::from_str(&missing.body_mut().read_to_string().unwrap()).unwrap();
    assert_eq!(body["message"], "There is no workspace nope.");
}
