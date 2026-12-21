//! HT-155: the website read's requests, safe against SSRF. Each host is resolved here, once, and every address it
//! resolves to is checked (`allowed`); ureq then connects only to those checked addresses (`Pinned`), so a second DNS
//! answer can't swap in another. Redirects are followed here, at most `MAX_REDIRECTS`, each checked again. No proxy, no
//! compression, no cookies; every request stops at the read's deadline.

use super::{DIDNT_ANSWER, Guard, MAX_REDIRECTS, NO_PAGE, NOT_ALLOWED, PAGE_LIMIT, TOO_BIG, USER_AGENT};
use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs};
use std::time::Instant;
use ureq::config::Config;
use ureq::http::{Response, Uri, header};
use ureq::unversioned::resolver::{ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};
use ureq::{Agent, Body};
use url::{Host, Url};

/// Why a request gave nothing; `line` is what the project page says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Failure {
    DidntAnswer,
    NoPage,
    TooBig,
    NotAllowed,
}

impl Failure {
    pub(super) fn line(self) -> &'static str {
        match self {
            Failure::DidntAnswer => DIDNT_ANSWER,
            Failure::NoPage => NO_PAGE,
            Failure::TooBig => TOO_BIG,
            Failure::NotAllowed => NOT_ALLOWED,
        }
    }
}

/// A page read: where it ended up after its redirects, and its HTML up to the end of `<head>`.
pub(super) struct Page {
    pub url: Url,
    pub html: String,
}

/// Whether a read may connect to `ip`: not this computer (unless `loopback`, tests only) and not a local network.
/// An IPv6 address that carries an IPv4 one (mapped, compatible, NAT64, 6to4) is judged by that IPv4 address.
pub(super) fn allowed(ip: IpAddr, loopback: bool) -> bool {
    match ip {
        IpAddr::V4(v4) => v4_allowed(v4, loopback),
        IpAddr::V6(v6) => match inner_v4(v6) {
            Some(v4) => v4_allowed(v4, loopback),
            None if v6.is_loopback() => loopback,
            None => {
                let s = v6.segments();
                !(v6.is_unspecified()
                    // link-local fe80::/10, and the old site-local fec0::/10
                    || (s[0] & 0xffc0) == 0xfe80
                    || (s[0] & 0xffc0) == 0xfec0
                    // unique local fc00::/7
                    || (s[0] & 0xfe00) == 0xfc00
                    // multicast ff00::/8
                    || (s[0] & 0xff00) == 0xff00)
            }
        },
    }
}

fn v4_allowed(ip: Ipv4Addr, loopback: bool) -> bool {
    let o = ip.octets();
    if o[0] == 127 {
        return loopback;
    }
    !(o[0] == 0                                    // unspecified, "this network" 0.0.0.0/8
        || o[0] == 10                              // private 10/8
        || (o[0] == 172 && (o[1] & 0xf0) == 16)    // private 172.16/12
        || (o[0] == 192 && o[1] == 168)            // private 192.168/16
        || (o[0] == 169 && o[1] == 254)            // link-local 169.254/16
        || (o[0] == 100 && (o[1] & 0xc0) == 64)    // CGNAT 100.64/10
        || o[0] >= 224)                            // multicast 224/4, reserved 240/4, broadcast
}

/// The IPv4 address an IPv6 one carries: IPv4-mapped (::ffff:a.b.c.d), IPv4-compatible (::a.b.c.d, but :: and ::1),
/// NAT64 (64:ff9b::/96) and 6to4 (2002::/16).
fn inner_v4(v6: Ipv6Addr) -> Option<Ipv4Addr> {
    let s = v6.segments();
    let o = v6.octets();
    let last = Ipv4Addr::new(o[12], o[13], o[14], o[15]);
    if s[..5] == [0; 5] && s[5] == 0xffff {
        return Some(last);
    }
    if s[..6] == [0; 6] && !(s[6] == 0 && s[7] <= 1) {
        return Some(last);
    }
    if s[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
        return Some(last);
    }
    if s[0] == 0x2002 {
        return Some(Ipv4Addr::new(o[2], o[3], o[4], o[5]));
    }
    None
}

/// The addresses ureq may connect to for one request: those `checked` gave, and no others.
#[derive(Debug)]
struct Pinned(Vec<SocketAddr>);

impl Resolver for Pinned {
    fn resolve(&self, _uri: &Uri, _config: &Config, _timeout: NextTimeout) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let mut out = self.empty();
        for a in self.0.iter().take(16) {
            out.push(*a);
        }
        if self.0.is_empty() { Err(ureq::Error::HostNotFound) } else { Ok(out) }
    }
}

/// The addresses `url` may be read from: http(s) only; its host, resolved once (before the deadline), with every address
/// it resolves to allowed by `guard`. One address refused refuses them all.
fn checked(url: &Url, guard: Guard, deadline: Instant) -> Result<Vec<SocketAddr>, Failure> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err(Failure::NotAllowed);
    }
    let port = url.port_or_known_default().ok_or(Failure::NotAllowed)?;
    let addrs = match url.host().ok_or(Failure::NotAllowed)? {
        Host::Ipv4(ip) => vec![SocketAddr::new(IpAddr::V4(ip), port)],
        Host::Ipv6(ip) => vec![SocketAddr::new(IpAddr::V6(ip), port)],
        Host::Domain(name) => {
            if !guard.allows_name(name) {
                return Err(Failure::NotAllowed);
            }
            lookup(name, port, deadline)?
        }
    };
    if addrs.is_empty() {
        return Err(Failure::DidntAnswer);
    }
    if addrs.iter().all(|a| guard.allows(a.ip())) { Ok(addrs) } else { Err(Failure::NotAllowed) }
}

/// `name`'s addresses, from the system's resolver, given up at the deadline.
fn lookup(name: &str, port: u16, deadline: Instant) -> Result<Vec<SocketAddr>, Failure> {
    let left = deadline.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return Err(Failure::DidntAnswer);
    }
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let name = name.to_string();
    std::thread::Builder::new()
        .name("site-lookup".into())
        .spawn(move || {
            let found = (name.as_str(), port).to_socket_addrs().map(|a| a.collect::<Vec<_>>());
            let _ = tx.send(found);
        })
        .map_err(|_| Failure::DidntAnswer)?;
    match rx.recv_timeout(left) {
        Ok(Ok(addrs)) => Ok(addrs),
        _ => Err(Failure::DidntAnswer),
    }
}

/// One GET of `url` from `addrs` only, no redirect followed, stopping at the deadline. Any status comes back.
fn get(url: &Url, addrs: Vec<SocketAddr>, deadline: Instant, accept: &str) -> Result<Response<Body>, Failure> {
    let left = deadline.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return Err(Failure::DidntAnswer);
    }
    let config = Agent::config_builder()
        .timeout_global(Some(left))
        .max_redirects(0)
        .http_status_as_error(false)
        .proxy(None)
        .user_agent(USER_AGENT)
        .accept(accept)
        .max_response_header_size(64 * 1024)
        .build();
    let agent = Agent::with_parts(config, DefaultConnector::new(), Pinned(addrs));
    // Without user name, password or fragment: they aren't sent
    let mut bare = url.clone();
    let _ = bare.set_username("");
    let _ = bare.set_password(None);
    bare.set_fragment(None);
    agent.get(bare.as_str()).call().map_err(|_| Failure::DidntAnswer)
}

/// GETs `start`, following at most `MAX_REDIRECTS` redirects, each address checked first: where it ended up and the answer
/// there, a success. Another redirect after those, or an error status, is `DidntAnswer`.
fn fetch(start: &Url, guard: Guard, deadline: Instant, accept: &str) -> Result<(Url, Response<Body>), Failure> {
    let mut url = start.clone();
    for hop in 0..=MAX_REDIRECTS {
        let addrs = checked(&url, guard, deadline)?;
        let resp = get(&url, addrs, deadline, accept)?;
        let status = resp.status().as_u16();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            if hop == MAX_REDIRECTS {
                return Err(Failure::DidntAnswer);
            }
            let to = resp.headers().get(header::LOCATION).and_then(|l| l.to_str().ok()).ok_or(Failure::DidntAnswer)?;
            url = url.join(to.trim()).map_err(|_| Failure::DidntAnswer)?;
            continue;
        }
        if !(200..300).contains(&status) {
            return Err(Failure::DidntAnswer);
        }
        return Ok((url, resp));
    }
    Err(Failure::DidntAnswer)
}

/// The answer's media type, lower case, without its parameters, and its charset when it names one.
fn content_type(resp: &Response<Body>) -> (Option<String>, Option<String>) {
    let Some(raw) = resp.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()) else { return (None, None) };
    let mut parts = raw.split(';');
    let mime = parts.next().map(|m| m.trim().to_ascii_lowercase()).filter(|m| !m.is_empty());
    let charset = parts.find_map(|p| {
        let (k, v) = p.split_once('=')?;
        k.trim().eq_ignore_ascii_case("charset").then(|| v.trim().trim_matches(['"', '\'']).to_string())
    });
    (mime, charset)
}

/// Reads the page at `start`: HTML only (`NoPage`), up to the end of its `<head>` (or the start of `<body>`), at most
/// `PAGE_LIMIT` bytes (`TooBig` when it is reached first), decoded from its charset.
pub(super) fn page(start: &Url, guard: Guard, deadline: Instant) -> Result<Page, Failure> {
    let (url, resp) = fetch(start, guard, deadline, "text/html,application/xhtml+xml;q=0.9,*/*;q=0.1")?;
    let (mime, charset) = content_type(&resp);
    if !matches!(mime.as_deref(), Some("text/html" | "application/xhtml+xml")) {
        return Err(Failure::NoPage);
    }
    let mut reader = resp.into_body().into_reader().take(PAGE_LIMIT as u64);
    let mut buf: Vec<u8> = Vec::with_capacity(16 * 1024);
    let mut chunk = [0u8; 8192];
    loop {
        let n = reader.read(&mut chunk).map_err(|_| Failure::DidntAnswer)?;
        if n == 0 {
            break;
        }
        let from = buf.len().saturating_sub(7);
        buf.extend_from_slice(&chunk[..n]);
        if let Some(end) = head_end(&buf, from) {
            buf.truncate(end);
            return Ok(Page { url, html: super::head::decode(&buf, charset.as_deref()) });
        }
        if buf.len() >= PAGE_LIMIT {
            return Err(Failure::TooBig);
        }
    }
    Ok(Page { url, html: super::head::decode(&buf, charset.as_deref()) })
}

/// Where `</head` or `<body` starts in `buf`, looking from `from` on (ASCII, any case).
fn head_end(buf: &[u8], from: usize) -> Option<usize> {
    let hay = &buf[from.min(buf.len())..];
    let at = |needle: &[u8]| hay.windows(needle.len()).position(|w| w.eq_ignore_ascii_case(needle));
    match (at(b"</head"), at(b"<body")) {
        (Some(a), Some(b)) => Some(from + a.min(b)),
        (Some(a), None) | (None, Some(a)) => Some(from + a),
        (None, None) => None,
    }
}

/// Reads the file at `url` (an icon): its media type and at most `limit` bytes; a bigger one is `TooBig`.
pub(super) fn bytes(url: &Url, guard: Guard, deadline: Instant, limit: usize) -> Result<(Option<String>, Vec<u8>), Failure> {
    let (_, resp) = fetch(url, guard, deadline, "image/*,*/*;q=0.5")?;
    let (mime, _) = content_type(&resp);
    let mut out = Vec::new();
    resp.into_body().into_reader().take(limit as u64 + 1).read_to_end(&mut out).map_err(|_| Failure::DidntAnswer)?;
    if out.len() > limit {
        return Err(Failure::TooBig);
    }
    Ok((mime, out))
}
