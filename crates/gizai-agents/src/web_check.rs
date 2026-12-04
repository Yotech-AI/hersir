//! The check of the PWA that app.hersir.dev serves (GA-401; docs/research/hersir-cloud-personal.md 3.13, "The PWA's
//! code"): is every file it serves in the signed release it says it is? A web app's code comes from its server every
//! time, so whoever controls app.hersir.dev could serve code that uses the phones' keys; this shows it when that happens.
//! The app decides when (src-tauri/src/remote/check_web.rs: once a day while Use from other devices is on); this is how.
//! - Each release has hersir-web-X.Y.Z.zip, which Release builds packs from npm run build:web with the list of every file
//!   it serves and its sha256, hersir-web.json (scripts/web-release.mjs). The release's SHA256SUMS lists the zip, so the
//!   release's signature covers it, and Deploy app.hersir.dev (.github/workflows/deploy-web.yml) serves exactly its files.
//! - The check reads the list app.hersir.dev serves, which names its release (version and commit), and every file the
//!   list names at its own address (`https://app.hersir.dev/<path>`), each of which must have its sha256, and `/`, the
//!   page a phone opens, which must be index.html. Then the release: its signature, hersir-X.Y.Z.sig, must check with the
//!   release keys (`release_sig`) over "hersir vX.Y.Z <commit>" and its SHA256SUMS; its hersir-web-X.Y.Z.zip must match
//!   its line there; and the list in the zip must be the one app.hersir.dev serves, byte for byte.
//! - No answer, a server error (5xx), a refusal (401, 403, 407), a timeout or too many requests (408, 429), from
//!   app.hersir.dev or from GitHub, is no verdict (`Outcome::Unreachable`): being unable to reach it isn't a mismatch.
//!   Anything else that isn't the signed release is one: a file that differs, is missing or is sent elsewhere (a
//!   redirect), a list that can't be read, a release without its zip or signature, or a signature that doesn't check.
//! - Requests carry Hersir's version as their user agent and nothing about you. app.hersir.dev's redirects are never
//!   followed (a file sent elsewhere isn't served at its address); GitHub's downloads are, to its own storage, over https.
use std::collections::BTreeMap;
use std::io::Read;
use std::path::PathBuf;
use std::time::Duration;

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::release_sig::{self, SigProblem, Signer};
use crate::update::{self, SUMS_NAME, Version};

/// Where the PWA is served.
pub const WEB_URL: &str = "https://app.hersir.dev";
/// The list of the files it serves, at its root and in its zip.
pub const LIST_NAME: &str = "hersir-web.json";
/// How long one request may take.
pub const LIMIT: Duration = Duration::from_secs(30);
/// The largest list, signature or SHA256SUMS Hersir reads: each is far smaller.
const SMALL_MAX: u64 = 1 << 20;
/// The largest file app.hersir.dev serves (Workers static assets: 25 MiB a file).
const FILE_MAX: u64 = 25 << 20;
/// The largest zip of the PWA Hersir downloads.
const ZIP_MAX: u64 = 200 << 20;

/// The name of release `version`'s PWA: hersir-web-X.Y.Z.zip.
pub fn zip_name(version: &str) -> String {
    format!("hersir-web-{version}.zip")
}

/// Where Hersir's release `tag` has its files on GitHub, as `<address>/<file name>`.
pub fn release_files_url(tag: &str) -> String {
    format!("https://github.com/Yotech-AI/hersir/releases/download/{tag}")
}

/// Where the check reads: app.hersir.dev, a release's files and the release keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Places {
    /// The PWA's address: `WEB_URL`, or HERSIR_WEB_URL (a test's local server).
    pub web: String,
    /// Where a release's files are, as `<address>/<file name>`: None for GitHub's downloads of Hersir's releases
    /// (`release_files_url`), else one folder for any release: HERSIR_BUILDS_URL, which the one-line installs read too (a
    /// test's fake release).
    pub builds: Option<String>,
    /// An allowed-signers file to check signatures with instead of the release keys built into Hersir:
    /// HERSIR_RELEASE_SIGNERS, for tests that sign fake releases with a throwaway key.
    pub signers: Option<PathBuf>,
}

impl Default for Places {
    fn default() -> Places {
        Places { web: WEB_URL.to_string(), builds: None, signers: None }
    }
}

impl Places {
    /// app.hersir.dev and GitHub with the built-in keys, unless HERSIR_WEB_URL, HERSIR_BUILDS_URL (or GIZAI_BUILDS_URL)
    /// or HERSIR_RELEASE_SIGNERS say otherwise.
    pub fn from_env() -> Places {
        let var = |name: &str| crate::os::hersir_var(name).map(|v| v.to_string_lossy().trim().to_string()).filter(|v| !v.is_empty());
        Places {
            web: var("WEB_URL").unwrap_or_else(|| WEB_URL.to_string()),
            builds: var("BUILDS_URL"),
            signers: std::env::var_os(release_sig::SIGNERS_VAR).filter(|v| !v.is_empty()).map(PathBuf::from),
        }
    }
}

/// The list of the files app.hersir.dev serves (hersir-web.json, as scripts/web-release.mjs writes it).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct List {
    /// "hersir-web"
    pub app: String,
    /// The release it is from: "1.2.0".
    pub version: String,
    /// The 40-character id of that release's commit.
    pub commit: String,
    /// Each file's path (its address under app.hersir.dev) and its sha256, in lowercase hex.
    pub files: BTreeMap<String, String>,
}

/// Reads a list. Err: why it isn't one, in a few words.
pub fn parse_list(bytes: &[u8]) -> Result<List, String> {
    let list: List = serde_json::from_slice(bytes).map_err(|e| format!("it isn't the PWA's list ({e})"))?;
    if list.app != "hersir-web" {
        return Err(format!("it is the list of {:?}, not of hersir-web", list.app));
    }
    if Version::parse(&list.version).is_none_or(|v| v.to_string() != list.version) {
        return Err(format!("its version, {:?}, isn't like 1.2.3", list.version));
    }
    if !is_hex(&list.commit, 40) {
        return Err(format!("its commit, {:?}, isn't a 40-character commit id", list.commit));
    }
    if let Some((path, _)) = list.files.iter().find(|(p, sum)| !plain_path(p) || !is_hex(sum, 64)) {
        return Err(format!("it names {path:?} without a plain path and a sha256"));
    }
    if !list.files.contains_key("index.html") {
        return Err("it names no index.html".into());
    }
    Ok(list)
}

/// Whether `path` is one the list may name: parts of letters, digits, ".", "_" and "-" that start with a letter or a
/// digit, joined by "/" (as scripts/web-release.mjs writes them). So it needs no escaping in an address, and can't leave
/// the PWA's folder.
pub fn plain_path(path: &str) -> bool {
    !path.is_empty() && path.len() <= 512 && path.split('/').all(|part| {
        let b = part.as_bytes();
        b.first().is_some_and(u8::is_ascii_alphanumeric) && b.iter().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'))
    })
}

fn is_hex(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The sha256 of `bytes`, in lowercase hex.
pub fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// The list in `zip` (hersir-web-X.Y.Z.zip), as its bytes. Err: why there is none, in a few words.
pub fn list_in_zip(zip: &[u8]) -> Result<Vec<u8>, String> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip)).map_err(|e| format!("it isn't a zip ({e})"))?;
    let file = archive.by_name(LIST_NAME).map_err(|_| format!("it has no {LIST_NAME}"))?;
    let mut out = Vec::new();
    file.take(SMALL_MAX + 1).read_to_end(&mut out).map_err(|e| format!("its {LIST_NAME} can't be read ({e})"))?;
    if out.len() as u64 > SMALL_MAX {
        return Err(format!("its {LIST_NAME} is over 1 MiB"));
    }
    Ok(out)
}

/// What the check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// app.hersir.dev serves Hersir `version`'s signed PWA: every file as signed.
    Matches { version: String },
    /// It serves files that aren't in a signed release: the release its list names (None: it serves no list Hersir can
    /// read), and why, in a few words.
    Mismatch { version: Option<String>, why: String },
    /// It, or GitHub, couldn't be reached or gave no verdict: why, in a few words.
    Unreachable(String),
}

fn mismatch(version: Option<&str>, why: String) -> Outcome {
    Outcome::Mismatch { version: version.map(String::from), why }
}

/// An answer that says nothing about what is served: a server error, a refusal, a timeout or too many requests.
fn no_verdict(status: u16) -> bool {
    status >= 500 || matches!(status, 401 | 403 | 407 | 408 | 429)
}

/// One request's answer.
enum Answer {
    /// 200, with its body.
    Body(Vec<u8>),
    /// 200, with a body over the limit.
    TooBig,
    /// Another status: a redirect (never followed on app.hersir.dev), a 404 or an error.
    Status(u16),
    /// No answer: why, in a few words.
    Failed(String),
}

/// An agent for `base`: no redirect followed, or up to five (GitHub's downloads), over https only unless `base` is http
/// (a test's local server, which no proxy stands in for).
fn agent(base: &str, redirects: bool) -> ureq::Agent {
    let mut config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(LIMIT))
        .max_redirects(if redirects { 5 } else { 0 })
        .https_only(base.starts_with("https://"))
        .user_agent(format!("Hersir/{}", env!("CARGO_PKG_VERSION")));
    if is_local(base) {
        config = config.proxy(None);
    }
    config.build().into()
}

/// Whether `base` is on this computer (a test's local server).
fn is_local(base: &str) -> bool {
    let rest = base.split_once("://").map_or(base, |(_, r)| r);
    let host = rest.split('/').next().unwrap_or(rest);
    let host = if host.starts_with('[') { host.split(']').next().map(|h| format!("{h}]")).unwrap_or_default() } else { host.split(':').next().unwrap_or(host).to_string() };
    matches!(host.as_str(), "127.0.0.1" | "localhost" | "[::1]")
}

/// GETs `url`, reading at most `max` bytes of it.
fn get(agent: &ureq::Agent, url: &str, max: u64) -> Answer {
    let mut answer = match agent.get(url).header("Cache-Control", "no-cache").call() {
        Ok(a) => a,
        Err(e) => return Answer::Failed(no_answer(url, e)),
    };
    let status = answer.status().as_u16();
    if status != 200 {
        return Answer::Status(status);
    }
    match answer.body_mut().with_config().limit(max).read_to_vec() {
        Ok(body) => Answer::Body(body),
        Err(ureq::Error::BodyExceedsLimit(_)) => Answer::TooBig,
        Err(e) => Answer::Failed(no_answer(url, e)),
    }
}

/// A request that got no answer, in a few words.
fn no_answer(url: &str, e: ureq::Error) -> String {
    let why = match &e {
        ureq::Error::Timeout(_) => format!("no answer within {} seconds", LIMIT.as_secs()),
        ureq::Error::Io(io) if io.kind() == std::io::ErrorKind::TimedOut => format!("no answer within {} seconds", LIMIT.as_secs()),
        ureq::Error::Io(io) if io.kind() == std::io::ErrorKind::ConnectionRefused => "it refused the connection".to_string(),
        ureq::Error::HostNotFound => "the address wasn't found".to_string(),
        ureq::Error::ConnectionFailed => "the connection failed".to_string(),
        ureq::Error::Tls(_) | ureq::Error::Rustls(_) => "the secure connection (TLS) failed".to_string(),
        other => other.to_string(),
    };
    format!("Can't reach {url}: {why}")
}

/// Why a release's signature doesn't check, in a few words.
fn sig_problem(name: &str, problem: SigProblem) -> String {
    match problem {
        SigProblem::Unreadable(e) => format!("{name} isn't a signature Hersir can read ({e})"),
        SigProblem::Namespace(n) => format!("{name} is a signature for {n}, not for Hersir's releases"),
        SigProblem::OtherKey(f) => format!("{name} is signed with a key that isn't one of Hersir's release keys ({f})"),
        SigProblem::NoMatch => format!("{name} doesn't sign this commit and SHA256SUMS"),
    }
}

/// Checks what `places.web` serves against the signed release its list names (see the module's doc).
pub fn check(places: &Places) -> Outcome {
    let signers = match release_sig::signers(places.signers.as_deref()) {
        Ok(s) => s,
        Err(why) => return Outcome::Unreachable(why),
    };
    check_with(places, &signers)
}

/// `check`, with the keys `signers`.
pub fn check_with(places: &Places, signers: &[Signer]) -> Outcome {
    let web = places.web.trim_end_matches('/');
    let site = agent(web, false);
    // the list it serves, which names its release
    let served = match get(&site, &format!("{web}/{LIST_NAME}"), SMALL_MAX) {
        Answer::Body(b) => b,
        Answer::Failed(why) => return Outcome::Unreachable(why),
        Answer::Status(s) if no_verdict(s) => return Outcome::Unreachable(format!("{web}/{LIST_NAME} answered HTTP {s}")),
        Answer::Status(404 | 410) => return no_list(&site, web),
        Answer::Status(s) => return mismatch(None, format!("it doesn't serve {LIST_NAME} (HTTP {s})")),
        Answer::TooBig => return mismatch(None, format!("its {LIST_NAME} is over 1 MiB")),
    };
    let list = match parse_list(&served) {
        Ok(l) => l,
        Err(why) => return mismatch(None, format!("its {LIST_NAME} can't be read: {why}")),
    };
    let version = list.version.as_str();
    // every file the list names, at its own address, and the page a phone opens, which is index.html
    let pages = list.files.iter().map(|(path, sum)| (format!("{web}/{path}"), path.as_str(), sum))
        .chain(list.files.get("index.html").map(|sum| (format!("{web}/"), "/", sum)));
    for (url, path, want) in pages {
        match get(&site, &url, FILE_MAX) {
            Answer::Body(b) if sha256(&b) == *want => {}
            Answer::Body(_) => return mismatch(Some(version), format!("{path} isn't the file {LIST_NAME} names")),
            Answer::TooBig => return mismatch(Some(version), format!("{path} is over 25 MiB, so it isn't the file {LIST_NAME} names")),
            Answer::Status(s) if no_verdict(s) => return Outcome::Unreachable(format!("{url} answered HTTP {s}")),
            Answer::Status(s) => return mismatch(Some(version), format!("{path} isn't served at its address (HTTP {s})")),
            Answer::Failed(why) => return Outcome::Unreachable(why),
        }
    }
    // the release it names: its signature over its commit and SHA256SUMS, and its zip, whose list is the one served
    let tag = format!("v{version}");
    let builds = places.builds.clone().unwrap_or_else(|| release_files_url(&tag));
    let builds = builds.trim_end_matches('/');
    let github = agent(builds, true);
    let fetch = |name: &str, max: u64| -> Result<Vec<u8>, Outcome> {
        match get(&github, &format!("{builds}/{name}"), max) {
            Answer::Body(b) => Ok(b),
            Answer::Status(404 | 410) => Err(mismatch(Some(version), format!("Hersir {tag} has no {name}"))),
            Answer::Status(s) => Err(Outcome::Unreachable(format!("{builds}/{name} answered HTTP {s}"))),
            Answer::TooBig => Err(mismatch(Some(version), format!("Hersir {tag}'s {name} is far too big for what it should be"))),
            Answer::Failed(why) => Err(Outcome::Unreachable(why)),
        }
    };
    let sig_name = update::signature_name(version);
    let (sums, sig) = match (fetch(SUMS_NAME, SMALL_MAX), fetch(&sig_name, SMALL_MAX)) {
        (Ok(sums), Ok(sig)) => (sums, sig),
        (Err(o), _) | (_, Err(o)) => return o,
    };
    if let Err(problem) = release_sig::verify(&sig, &release_sig::message(&tag, &list.commit, &sums), signers) {
        return mismatch(Some(version), format!("the signature of {tag} doesn't check: {}", sig_problem(&sig_name, problem)));
    }
    let zip_file = zip_name(version);
    let Some(want) = update::checksum_for(&String::from_utf8_lossy(&sums), &zip_file) else {
        return mismatch(Some(version), format!("the signed {SUMS_NAME} of {tag} has no {zip_file}"));
    };
    let zip = match fetch(&zip_file, ZIP_MAX) {
        Ok(z) => z,
        Err(o) => return o,
    };
    if sha256(&zip) != want {
        return mismatch(Some(version), format!("{tag}'s {zip_file} doesn't match its signed {SUMS_NAME}"));
    }
    match list_in_zip(&zip) {
        Ok(signed) if signed == served => Outcome::Matches { version: version.to_string() },
        Ok(_) => mismatch(Some(version), format!("the {LIST_NAME} it serves isn't the one in {tag}'s signed {zip_file}")),
        Err(why) => mismatch(Some(version), format!("{tag}'s signed {zip_file}: {why}")),
    }
}

/// app.hersir.dev has no list: it serves a page without one (or sends `/` elsewhere), which is a mismatch, or nothing at
/// all (not deployed yet), which is no verdict.
fn no_list(site: &ureq::Agent, web: &str) -> Outcome {
    match get(site, &format!("{web}/"), FILE_MAX) {
        Answer::Body(_) | Answer::TooBig => mismatch(None, format!("it serves a page without {LIST_NAME}")),
        Answer::Status(s @ 300..=399) => mismatch(None, format!("it sends / elsewhere (HTTP {s}) and serves no {LIST_NAME}")),
        Answer::Status(s) => Outcome::Unreachable(format!("it serves nothing: no {LIST_NAME} and HTTP {s} at /")),
        Answer::Failed(why) => Outcome::Unreachable(why),
    }
}
