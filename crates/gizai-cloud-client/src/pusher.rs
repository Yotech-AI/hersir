//! A Pusher-protocol client on `tungstenite` (PROTOCOL.md, *Reverb*; GA-325): what Hersir's doorbell talks to Reverb
//! with. It connects to `wss://<server>/app/<key>?protocol=7` (`ws://` only on this computer, the fake's), reads the
//! connection's `socket_id`, subscribes to channels with the signature `POST /broadcasting/auth` gave
//! (`Api::channel_auth`), sends client events, answers Reverb's pings and pings it after `activity_timeout` of silence.
//!
//! Blocking, one connection per `Socket`: `poll` waits at most `POLL` for one message, so one thread can read and write
//! in turn. TLS is rustls with ring and webpki-roots' certificates, as ureq's. Everything here blocks.
use std::io::{self, ErrorKind, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tungstenite::protocol::WebSocket;
use tungstenite::{Message, client::IntoClientRequest};

use crate::relay::ChannelAuth;
use crate::util::{host_of, is_loopback};
use crate::{Error, Result};

/// Reverb's public app key on Hersir Cloud (built in, not a secret).
pub const APP_KEY: &str = "e99e6509832b832ea4bd";
/// The Pusher protocol's version.
pub const PROTOCOL: u32 = 7;
/// How long `poll` waits for a message.
pub const POLL: Duration = Duration::from_millis(200);
/// How long connecting, its TLS and its WebSocket handshake may take.
pub const CONNECT_LIMIT: Duration = Duration::from_secs(15);
/// How long Reverb has to answer a ping.
pub const PONG_LIMIT: Duration = Duration::from_secs(30);
/// The most of one message Hersir reads: Reverb's limit (65 KiB) and some room.
const MESSAGE_LIMIT: usize = 128 * 1024;

/// A message from Reverb: an event, on a channel or on the connection.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    /// `pusher_internal:subscription_succeeded`, `device.online`, `client-m`, …
    pub event: String,
    pub channel: Option<String>,
    /// The event's data, read as JSON when it is a JSON text (as Pusher sends it).
    pub data: Value,
    /// The presence member who sent a client event, when Reverb says.
    pub user_id: Option<String>,
}

/// The TCP connection, with TLS or (on this computer) without.
pub enum Stream {
    Plain(TcpStream),
    Tls(Box<rustls::StreamOwned<rustls::ClientConnection, TcpStream>>),
}

impl Stream {
    fn tcp(&self) -> &TcpStream {
        match self {
            Stream::Plain(s) => s,
            Stream::Tls(s) => s.get_ref(),
        }
    }
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Stream::Plain(s) => s.read(buf),
            Stream::Tls(s) => s.read(buf),
        }
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Stream::Plain(s) => s.write(buf),
            Stream::Tls(s) => s.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Stream::Plain(s) => s.flush(),
            Stream::Tls(s) => s.flush(),
        }
    }
}

/// One connection to Reverb.
pub struct Socket {
    ws: WebSocket<Stream>,
    socket_id: String,
    activity: Duration,
    last_in: Instant,
    pinged: Option<Instant>,
}

impl std::fmt::Debug for Socket {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Socket").field("socket_id", &self.socket_id).finish_non_exhaustive()
    }
}

/// Reverb's address for a server and key: `wss://<host>/app/<key>?protocol=7&client=hersir&version=<version>`, or `ws://`
/// for an http server on this computer (the fake, or a local Reverb). `server` may be the socket's own address already
/// (`ws://`, `wss://`), as a debug build's `HERSIR_CLOUD_REVERB_URL` gives it.
pub fn socket_url(server: &str, key: &str) -> Result<String> {
    let s = server.trim().trim_end_matches('/');
    let (scheme, rest) = s.split_once("://").ok_or_else(|| Error::Local(format!("{s} isn't a web address")))?;
    let scheme = match scheme.to_ascii_lowercase().as_str() {
        "https" | "wss" => "wss",
        "http" | "ws" => "ws",
        other => return Err(Error::Local(format!("Hersir can't reach Reverb over {other}"))),
    };
    let host = host_of(&format!("http://{rest}")).ok_or_else(|| Error::Local(format!("{s} isn't a web address")))?;
    if scheme == "ws" && !is_loopback(&host) {
        return Err(Error::Local(format!("{s} isn't secure: Hersir only talks to Reverb over wss")));
    }
    let authority = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    let key: String = key.trim().chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).collect();
    Ok(format!("{scheme}://{authority}/app/{key}?protocol={PROTOCOL}&client=hersir&version={}&flash=false", env!("CARGO_PKG_VERSION")))
}

/// Connects to Reverb at `url` (`socket_url`) and waits for its `pusher:connection_established`.
pub fn connect(url: &str) -> Result<Socket> {
    let unreachable = |why: String| Error::Network(format!("Couldn't reach Hersir Cloud's Reverb: {why}"));
    let (scheme, rest) = url.split_once("://").ok_or_else(|| Error::Local(format!("{url} isn't a web address")))?;
    let authority = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    let tls = scheme.eq_ignore_ascii_case("wss");
    let host = host_of(&format!("http://{authority}")).ok_or_else(|| Error::Local(format!("{url} isn't a web address")))?;
    let port = authority.rsplit_once(':').filter(|(_, p)| !p.contains(']')).and_then(|(_, p)| p.parse::<u16>().ok())
        .unwrap_or(if tls { 443 } else { 80 });
    let bare = host.trim_start_matches('[').trim_end_matches(']').to_string();
    let addrs: Vec<_> = (bare.as_str(), port).to_socket_addrs().map_err(|e| unreachable(format!("the address wasn't found ({e})")))?.collect();
    let mut last = None;
    let mut tcp = None;
    for a in addrs {
        match TcpStream::connect_timeout(&a, CONNECT_LIMIT) {
            Ok(s) => {
                tcp = Some(s);
                break;
            }
            Err(e) => last = Some(e),
        }
    }
    let tcp = tcp.ok_or_else(|| unreachable(last.map(|e| e.to_string()).unwrap_or_else(|| "the address wasn't found".into())))?;
    let _ = tcp.set_nodelay(true);
    tcp.set_read_timeout(Some(CONNECT_LIMIT)).map_err(|e| unreachable(e.to_string()))?;
    tcp.set_write_timeout(Some(CONNECT_LIMIT)).map_err(|e| unreachable(e.to_string()))?;
    let stream = if tls {
        let roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
        let config = rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()
            .map_err(|e| unreachable(e.to_string()))?
            .with_root_certificates(roots)
            .with_no_client_auth();
        let name = rustls::pki_types::ServerName::try_from(bare.clone()).map_err(|e| unreachable(e.to_string()))?;
        let conn = rustls::ClientConnection::new(Arc::new(config), name).map_err(|e| unreachable(format!("the secure connection (TLS) failed: {e}")))?;
        Stream::Tls(Box::new(rustls::StreamOwned::new(conn, tcp)))
    } else {
        Stream::Plain(tcp)
    };
    let request = url.into_client_request().map_err(|e| Error::Local(format!("{url} isn't a WebSocket address: {e}")))?;
    let config = tungstenite::protocol::WebSocketConfig::default().max_message_size(Some(MESSAGE_LIMIT)).max_frame_size(Some(MESSAGE_LIMIT));
    let (mut ws, _) = tungstenite::client::client_with_config(request, stream, Some(config))
        .map_err(|e| unreachable(format!("the WebSocket handshake failed: {e}")))?;
    // the first message is the connection's id
    let first = loop {
        match ws.read() {
            Ok(Message::Text(t)) => break t.to_string(),
            Ok(Message::Close(_)) => return Err(unreachable("it closed the connection".into())),
            Ok(_) => continue,
            Err(e) => return Err(unreachable(e.to_string())),
        }
    };
    let e = parse(&first).ok_or_else(|| unreachable("its first message wasn't the Pusher protocol's".into()))?;
    if e.event == "pusher:error" {
        return Err(unreachable(format!("it refused the connection ({})", e.data)));
    }
    if e.event != "pusher:connection_established" {
        return Err(unreachable(format!("it sent {} before the connection's id", e.event)));
    }
    let socket_id = e.data.get("socket_id").and_then(Value::as_str).unwrap_or_default().to_string();
    if socket_id.is_empty() {
        return Err(unreachable("it gave no socket id".into()));
    }
    let activity = e.data.get("activity_timeout").and_then(Value::as_u64).unwrap_or(30).clamp(5, 120);
    ws.get_ref().tcp().set_read_timeout(Some(POLL)).map_err(|e| unreachable(e.to_string()))?;
    Ok(Socket { ws, socket_id, activity: Duration::from_secs(activity), last_in: Instant::now(), pinged: None })
}

/// A Pusher message's text, read; `data` as JSON when it is a JSON text.
pub fn parse(text: &str) -> Option<Event> {
    let v: Value = serde_json::from_str(text).ok()?;
    let event = v.get("event")?.as_str()?.to_string();
    let channel = v.get("channel").and_then(Value::as_str).map(String::from);
    let data = match v.get("data") {
        Some(Value::String(s)) => serde_json::from_str(s).unwrap_or(Value::String(s.clone())),
        Some(d) => d.clone(),
        None => Value::Null,
    };
    let user_id = v.get("user_id").and_then(Value::as_str).map(String::from);
    Some(Event { event, channel, data, user_id })
}

impl Socket {
    /// The connection's id, which `POST /broadcasting/auth` signs.
    pub fn socket_id(&self) -> &str {
        &self.socket_id
    }

    /// `pusher:subscribe` to `channel` with its signature (a public channel needs none). Reverb answers with
    /// `pusher_internal:subscription_succeeded`, or `pusher:subscription_error`, in a later `poll`.
    pub fn subscribe(&mut self, channel: &str, auth: Option<&ChannelAuth>) -> Result<()> {
        let mut data = json!({ "channel": channel });
        if let Some(a) = auth {
            data["auth"] = Value::String(a.auth.clone());
            if let Some(cd) = &a.channel_data {
                data["channel_data"] = Value::String(cd.clone());
            }
        }
        self.send(&json!({ "event": "pusher:subscribe", "data": data }))
    }

    pub fn unsubscribe(&mut self, channel: &str) -> Result<()> {
        self.send(&json!({ "event": "pusher:unsubscribe", "data": { "channel": channel } }))
    }

    /// A client event (`client-…`) on a channel this connection subscribed to; `data` is a JSON object.
    pub fn trigger(&mut self, channel: &str, event: &str, data: &Value) -> Result<()> {
        self.send(&json!({ "event": event, "channel": channel, "data": data }))
    }

    fn send(&mut self, v: &Value) -> Result<()> {
        self.ws.send(Message::Text(v.to_string().into())).map_err(|e| Error::Network(format!("Reverb's connection closed: {e}")))
    }

    /// Waits at most `POLL` for one message: an event, or None. Pings are answered here, Reverb is pinged after its
    /// activity timeout of silence, and a ping it leaves unanswered for 30 seconds ends the connection (an error, as a
    /// closed connection is).
    pub fn poll(&mut self) -> Result<Option<Event>> {
        let gone = |why: String| Error::Network(format!("Reverb's connection closed: {why}"));
        if let Some(at) = self.pinged
            && at.elapsed() > PONG_LIMIT
        {
            return Err(gone("it stopped answering".into()));
        }
        if self.pinged.is_none() && self.last_in.elapsed() >= self.activity {
            self.send(&json!({ "event": "pusher:ping", "data": {} }))?;
            self.pinged = Some(Instant::now());
        }
        let text = match self.ws.read() {
            Ok(Message::Text(t)) => t.to_string(),
            Ok(Message::Close(_)) => return Err(gone("Reverb closed it".into())),
            Ok(Message::Ping(_) | Message::Pong(_) | Message::Binary(_) | Message::Frame(_)) => {
                self.last_in = Instant::now();
                return Ok(None);
            }
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => return Ok(None),
            Err(e) => return Err(gone(e.to_string())),
        };
        self.last_in = Instant::now();
        self.pinged = None;
        let Some(e) = parse(&text) else { return Ok(None) };
        match e.event.as_str() {
            "pusher:ping" => {
                self.send(&json!({ "event": "pusher:pong", "data": {} }))?;
                Ok(None)
            }
            "pusher:pong" => Ok(None),
            _ => Ok(Some(e)),
        }
    }

    /// Closes the connection.
    pub fn close(&mut self) {
        let _ = self.ws.close(None);
        let _ = self.ws.flush();
    }
}

impl Drop for Socket {
    fn drop(&mut self) {
        self.close();
    }
}
