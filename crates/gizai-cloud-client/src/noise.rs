//! Remote's session between a device and a host (PROTOCOL.md, *The session*; research 3.13 and 5.8; GA-325):
//! `Noise_KK_25519_AESGCM_SHA256` with `snow`, both sides knowing the other's X25519 key from Hersir Cloud's
//! `GET /devices` (HT-176).
//!
//! - **The handshake**: the prologue is `"hersir-remote/1" ‖ host id ‖ device id` (the ids in lowercase); the device
//!   starts. Its payload is `{ "v": 1, "app": "hersir-desktop 0.22.0", "scope_seen": "full" | "board" }`, the host's
//!   `{ "v": 1, "app": …, "name": "PC", "scope": "full" | "board", "min_device": "0.22.0" }`. Each side talks only to a
//!   Hersir of 0.22.0 or later (GA-386; the app's `remote::MIN_VERSION`): the first with the parts' places sealed in
//!   their frames and blob keys with a salt (GA-380), which an older one passes the handshake with and then can't read.
//! - **Messages**: JSON, at most 1 MiB, with one flag byte in front of it: 0 as it is, 1 deflated (raw DEFLATE, for a
//!   message over 1 KiB; the DEFLATE stream ends exactly where the text ends). That text is cut into parts of at most
//!   49,128 bytes (`PART_DATA`). Each part is sealed as one Noise transport message of at most 49,152 bytes
//!   (`FRAME_DATA`): its plaintext is the part's place, `p` and `of` as 4 bytes each, big-endian (`PART_HEAD`), then the
//!   part's bytes (GA-380). Each is sent as one `client-m` frame:
//!   `{ "s": <session id>, "n": <counter>, "p": <part, from 0>, "of": <parts>, "d": <base64 of the Noise message> }`.
//! - **Counters**: `n` counts a side's frames from 0 (the handshake's message is 0), one more for every frame. A frame
//!   whose `n` isn't the next one (a replay, a frame left out or two swapped), whose part isn't the next one, that
//!   doesn't open (a changed byte: AES-GCM's tag, with Noise's own nonce counting the same way), whose `p` or `of` isn't
//!   the one sealed in it, or whose message carries bytes after its DEFLATE stream (two messages glued into one, which
//!   would make the second vanish) ends the session: the caller drops it (`Session`'s keys are wiped then) and a device
//!   starts a new one.
//! - **12 hours** at most (`MAX_AGE`): then `seal` and `receive` refuse, and a device starts a new session.
//! - **Blob keys** (`Session::blob_key`): `HKDF-SHA256(ikm = the handshake hash, info = "hersir-blob" ‖ blob id ‖ salt)`,
//!   where the salt is 32 random bytes the blob's sender picks for each file (`BLOB_SALT`, GA-380), so two files never
//!   share a key, whatever ids Hersir Cloud gives. Each side takes a blob id once in a session (`take_blob_key`): one it
//!   saw before is refused.
//! - **Keys**: this computer's X25519 secret is handed to snow from a `Zeroizing` copy; the handshake hash and the blob
//!   keys derived from it are `Zeroizing`. snow keeps its own copies inside its states, which it doesn't wipe.
//!
//! `snow` is re-exported, so tests can run Noise's published test vectors against the same build and `PATTERN`.
use std::collections::HashSet;
use std::io::Write;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use hkdf::Hkdf;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::Sha256;
use zeroize::Zeroizing;

use crate::{Error, Result};

pub use snow;

/// The Noise protocol name.
pub const PATTERN: &str = "Noise_KK_25519_AESGCM_SHA256";
/// The prologue's start; the host's and the device's ids follow.
pub const PROLOGUE: &str = "hersir-remote/1";
/// The session's version, the payloads' `v`.
pub const VERSION: u64 = 1;
/// A session lasts at most this long.
pub const MAX_AGE: Duration = Duration::from_secs(12 * 60 * 60);
/// A message's JSON is at most 1 MiB; a larger answer goes as a blob (GA-374).
pub const MAX_MESSAGE: usize = 1 << 20;
/// A message over 1 KiB is deflated.
pub const DEFLATE_OVER: usize = 1024;
/// A frame's `d` is at most this many bytes before base64 (PROTOCOL.md).
pub const FRAME_DATA: usize = 49_152;
/// AES-GCM's tag.
const TAG: usize = 16;
/// The plaintext of one part's Noise message.
const PART: usize = FRAME_DATA - TAG;
/// What a part's plaintext starts with: its `p` and `of`, 4 bytes each, big-endian (GA-380).
pub const PART_HEAD: usize = 8;
/// A message's text in one part: at most 49,128 bytes.
pub const PART_DATA: usize = PART - PART_HEAD;
/// The most parts a message has.
const MAX_PARTS: u32 = (MAX_MESSAGE.div_ceil(PART_DATA) + 1) as u32;
/// A blob's salt: 32 random bytes its sender picks for each file (GA-380).
pub const BLOB_SALT: usize = 32;
/// A blob id that came again in one session (GA-380): Hersir Cloud gave it twice, or a message named it again.
pub const BLOB_AGAIN: &str = "That file has the id of an earlier file in this session, so Hersir didn't use it. Try again.";

/// One `client-m` frame's `data`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Frame {
    /// The session's id: 32 lowercase hex characters, made by the device.
    pub s: String,
    /// The sender's frame counter in this session, from 0.
    pub n: u64,
    /// This part of the message, from 0…
    pub p: u32,
    /// …of this many.
    pub of: u32,
    /// Base64 of one Noise message.
    pub d: String,
}

impl Frame {
    fn data(&self) -> Result<Vec<u8>> {
        let d = STANDARD.decode(self.d.trim()).map_err(|_| ended("a frame's data isn't base64"))?;
        if d.len() > FRAME_DATA {
            return Err(ended("a frame is larger than the protocol allows"));
        }
        Ok(d)
    }
}

/// Why a session ended, as `Error::Damaged`: a changed, replayed or reordered frame, or a handshake that failed.
fn ended(why: &str) -> Error {
    Error::Damaged(format!("The remote session ended: {why}."))
}

/// The Noise parameters (`PATTERN`).
pub fn params() -> snow::params::NoiseParams {
    PATTERN.parse().expect("the pattern is one snow knows")
}

/// The prologue for a host and a device.
pub fn prologue(host_id: &str, device_id: &str) -> Vec<u8> {
    let mut p = PROLOGUE.as_bytes().to_vec();
    p.extend_from_slice(host_id.trim().to_ascii_lowercase().as_bytes());
    p.extend_from_slice(device_id.trim().to_ascii_lowercase().as_bytes());
    p
}

/// A new session id: 16 random bytes in hex.
pub fn new_session_id() -> Result<String> {
    Ok(crate::util::hex(&crate::util::random::<16>()?))
}

fn noise_error(e: snow::Error) -> Error {
    ended(&format!("the handshake failed ({e})"))
}

fn builder<'a>(secret: &'a [u8; 32], their_pub: &'a [u8; 32], prologue: &'a [u8]) -> Result<snow::Builder<'a>> {
    snow::Builder::new(params()).local_private_key(secret).and_then(|b| b.remote_public_key(their_pub)).and_then(|b| b.prologue(prologue))
        .map_err(noise_error)
}

/// The device's side of a handshake, between its first message and the host's answer.
pub struct DeviceHandshake {
    state: snow::HandshakeState,
    session_id: String,
}

impl std::fmt::Debug for DeviceHandshake {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeviceHandshake").field("session_id", &self.session_id).finish_non_exhaustive()
    }
}

impl DeviceHandshake {
    /// Starts a session with a host: the first frame (`n` 0) carrying the device's payload.
    pub fn start(box_secret: &[u8; 32], host_box_pub: &[u8; 32], host_id: &str, device_id: &str, payload: &Value)
        -> Result<(DeviceHandshake, Frame)> {
        DeviceHandshake::start_with(box_secret, host_box_pub, host_id, device_id, payload, None)
    }

    /// `start` with a fixed ephemeral key: only for test vectors.
    #[doc(hidden)]
    pub fn start_with(box_secret: &[u8; 32], host_box_pub: &[u8; 32], host_id: &str, device_id: &str, payload: &Value,
                      ephemeral: Option<&[u8; 32]>) -> Result<(DeviceHandshake, Frame)> {
        let secret = Zeroizing::new(*box_secret);
        let prologue = prologue(host_id, device_id);
        let mut b = builder(&secret, host_box_pub, &prologue)?;
        if let Some(e) = ephemeral {
            b = b.fixed_ephemeral_key_for_testing_only(e);
        }
        let mut state = b.build_initiator().map_err(noise_error)?;
        let body = Zeroizing::new(serde_json::to_vec(payload).map_err(|e| Error::Local(e.to_string()))?);
        if body.len() > PART - 64 {
            return Err(Error::Local("The session's first payload is too large".into()));
        }
        let mut out = vec![0u8; FRAME_DATA];
        let len = state.write_message(&body, &mut out).map_err(noise_error)?;
        out.truncate(len);
        let session_id = new_session_id()?;
        let frame = Frame { s: session_id.clone(), n: 0, p: 0, of: 1, d: STANDARD.encode(&out) };
        Ok((DeviceHandshake { state, session_id }, frame))
    }

    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    /// Reads the host's answer (`n` 0 of the host): the session, and the host's payload.
    pub fn finish(mut self, frame: &Frame) -> Result<(Session, Value)> {
        if frame.s != self.session_id || frame.n != 0 || frame.p != 0 || frame.of != 1 {
            return Err(ended("the host's answer isn't the next frame"));
        }
        let d = frame.data()?;
        let mut body = Zeroizing::new(vec![0u8; FRAME_DATA]);
        let len = self.state.read_message(&d, &mut body).map_err(noise_error)?;
        let payload: Value = serde_json::from_slice(&body[..len]).map_err(|_| ended("the host's first payload isn't JSON"))?;
        let hash = Zeroizing::new(self.state.get_handshake_hash().to_vec());
        let transport = self.state.into_transport_mode().map_err(noise_error)?;
        Ok((Session::new(transport, self.session_id, hash), payload))
    }
}

/// The host's side of a handshake, between the device's first message and its answer.
pub struct HostHandshake {
    state: snow::HandshakeState,
    session_id: String,
}

impl std::fmt::Debug for HostHandshake {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HostHandshake").field("session_id", &self.session_id).finish_non_exhaustive()
    }
}

impl HostHandshake {
    /// Reads a device's first frame: the handshake, and the device's payload. It fails unless the device has the key
    /// `GET /devices` lists for it (`device_box_pub`).
    pub fn read(box_secret: &[u8; 32], device_box_pub: &[u8; 32], host_id: &str, device_id: &str, frame: &Frame)
        -> Result<(HostHandshake, Value)> {
        HostHandshake::read_with(box_secret, device_box_pub, host_id, device_id, frame, None)
    }

    /// `read` with a fixed ephemeral key: only for test vectors.
    #[doc(hidden)]
    pub fn read_with(box_secret: &[u8; 32], device_box_pub: &[u8; 32], host_id: &str, device_id: &str, frame: &Frame,
                     ephemeral: Option<&[u8; 32]>) -> Result<(HostHandshake, Value)> {
        if frame.n != 0 || frame.p != 0 || frame.of != 1 || frame.s.len() != 32 || !frame.s.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(ended("a session must start with its first frame"));
        }
        let secret = Zeroizing::new(*box_secret);
        let prologue = prologue(host_id, device_id);
        let mut b = builder(&secret, device_box_pub, &prologue)?;
        if let Some(e) = ephemeral {
            b = b.fixed_ephemeral_key_for_testing_only(e);
        }
        let mut state = b.build_responder().map_err(noise_error)?;
        let d = frame.data()?;
        let mut body = Zeroizing::new(vec![0u8; FRAME_DATA]);
        let len = state.read_message(&d, &mut body).map_err(noise_error)?;
        let payload: Value = serde_json::from_slice(&body[..len]).map_err(|_| ended("the device's first payload isn't JSON"))?;
        Ok((HostHandshake { state, session_id: frame.s.clone() }, payload))
    }

    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    /// Answers with the host's payload: the session, and the frame to send (`n` 0 of the host).
    pub fn answer(mut self, payload: &Value) -> Result<(Session, Frame)> {
        let body = Zeroizing::new(serde_json::to_vec(payload).map_err(|e| Error::Local(e.to_string()))?);
        if body.len() > PART - 64 {
            return Err(Error::Local("The session's first payload is too large".into()));
        }
        let mut out = vec![0u8; FRAME_DATA];
        let len = self.state.write_message(&body, &mut out).map_err(noise_error)?;
        out.truncate(len);
        let frame = Frame { s: self.session_id.clone(), n: 0, p: 0, of: 1, d: STANDARD.encode(&out) };
        let hash = Zeroizing::new(self.state.get_handshake_hash().to_vec());
        let transport = self.state.into_transport_mode().map_err(noise_error)?;
        Ok((Session::new(transport, self.session_id, hash), frame))
    }
}

/// A session after its handshake: seals messages into frames, and opens the other side's frames in order.
pub struct Session {
    transport: snow::TransportState,
    id: String,
    hash: Zeroizing<Vec<u8>>,
    started: Instant,
    /// The next `n` this side sends…
    sent: u64,
    /// …and expects.
    expect: u64,
    /// The parts of the message coming in.
    parts: Zeroizing<Vec<u8>>,
    of: u32,
    /// How many of its parts came.
    seen: u32,
    /// The blob ids this side sealed or opened a blob with in this session (GA-380): each is taken once.
    blob_ids: HashSet<String>,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session").field("id", &self.id).field("sent", &self.sent).field("expect", &self.expect).finish_non_exhaustive()
    }
}

impl Session {
    fn new(transport: snow::TransportState, id: String, hash: Zeroizing<Vec<u8>>) -> Session {
        Session {
            transport, id, hash, started: Instant::now(), sent: 1, expect: 1, parts: Zeroizing::new(Vec::new()), of: 0, seen: 0,
            blob_ids: HashSet::new(),
        }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    /// Noise's handshake hash: what the blob keys come from.
    pub fn handshake_hash(&self) -> &[u8] {
        &self.hash
    }

    /// The key a blob is sealed with: HKDF-SHA256 of the handshake hash, with `"hersir-blob" ‖ blob id ‖ salt` (GA-374;
    /// the salt since GA-380): the blob id in lowercase, the salt's 32 bytes as they are. The salt is random for each
    /// file, so two files never share a key, even with one blob id.
    pub fn blob_key(&self, blob_id: &str, salt: &[u8; BLOB_SALT]) -> Zeroizing<[u8; 32]> {
        let hk = Hkdf::<Sha256>::new(None, &self.hash);
        let mut info = b"hersir-blob".to_vec();
        info.extend_from_slice(blob_id.trim().to_ascii_lowercase().as_bytes());
        info.extend_from_slice(salt);
        let mut key = Zeroizing::new([0u8; 32]);
        let _ = hk.expand(&info, key.as_mut());
        key
    }

    /// `blob_key` for a blob this side seals or opens now: each blob id once in a session. One this side sealed or opened
    /// a blob with before (a Hersir Cloud that gives an id again, a message that names a blob again) is refused with
    /// `BLOB_AGAIN` (GA-380).
    pub fn take_blob_key(&mut self, blob_id: &str, salt: &[u8; BLOB_SALT]) -> Result<Zeroizing<[u8; 32]>> {
        if !self.blob_ids.insert(blob_id.trim().to_ascii_lowercase()) {
            return Err(Error::Damaged(BLOB_AGAIN.into()));
        }
        Ok(self.blob_key(blob_id, salt))
    }

    /// Whether it is older than 12 hours.
    pub fn expired(&self) -> bool {
        self.started.elapsed() >= MAX_AGE
    }

    /// For tests: as if the session started `ago` earlier.
    #[doc(hidden)]
    pub fn age_by(&mut self, ago: Duration) {
        if let Some(t) = self.started.checked_sub(ago) {
            self.started = t;
        }
    }

    /// Seals a message into its frames, to send in this order.
    pub fn seal(&mut self, message: &Value) -> Result<Vec<Frame>> {
        if self.expired() {
            return Err(ended("it is 12 hours old"));
        }
        let json = Zeroizing::new(serde_json::to_vec(message).map_err(|e| Error::Local(e.to_string()))?);
        if json.len() > MAX_MESSAGE {
            return Err(Error::Local("The message is larger than 1 MiB".into()));
        }
        let mut plain = Zeroizing::new(Vec::with_capacity(json.len() + 1));
        if json.len() > DEFLATE_OVER {
            plain.push(1);
            let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
            z.write_all(&json).map_err(|e| Error::Local(e.to_string()))?;
            plain.extend_from_slice(&Zeroizing::new(z.finish().map_err(|e| Error::Local(e.to_string()))?));
        } else {
            plain.push(0);
            plain.extend_from_slice(&json);
        }
        let chunks: Vec<&[u8]> = plain.chunks(PART_DATA).collect();
        let of = chunks.len() as u32;
        let mut frames = Vec::with_capacity(chunks.len());
        for (p, chunk) in chunks.into_iter().enumerate() {
            let p = p as u32;
            // the part's place is sealed with it (GA-380), so the relay can't change the frame's `p` or `of`
            let mut part = Zeroizing::new(Vec::with_capacity(PART_HEAD + chunk.len()));
            part.extend_from_slice(&p.to_be_bytes());
            part.extend_from_slice(&of.to_be_bytes());
            part.extend_from_slice(chunk);
            let mut out = vec![0u8; part.len() + TAG];
            let len = self.transport.write_message(&part, &mut out).map_err(|e| ended(&format!("a message couldn't be sealed ({e})")))?;
            out.truncate(len);
            frames.push(Frame { s: self.id.clone(), n: self.sent, p, of, d: STANDARD.encode(&out) });
            self.sent += 1;
        }
        Ok(frames)
    }

    /// Opens the other side's next frame: the message once its last part came, else None. Any frame that isn't the next
    /// one, or doesn't open, is an error: the session is over.
    pub fn receive(&mut self, frame: &Frame) -> Result<Option<Value>> {
        if self.expired() {
            return Err(ended("it is 12 hours old"));
        }
        if frame.s != self.id {
            return Err(ended("a frame of another session came in"));
        }
        if frame.n != self.expect {
            return Err(ended(if frame.n < self.expect { "a frame came again (a replay)" } else { "a frame came out of order" }));
        }
        let next_part = if self.of == 0 { 0 } else { self.seen };
        if frame.of == 0 || frame.of > MAX_PARTS || frame.p != next_part || (self.of != 0 && frame.of != self.of) {
            return Err(ended("a frame's parts came out of order"));
        }
        let d = frame.data()?;
        if d.len() <= TAG + PART_HEAD {
            return Err(ended("a frame is empty"));
        }
        let mut out = Zeroizing::new(vec![0u8; d.len()]);
        let len = self.transport.read_message(&d, &mut out).map_err(|_| ended("a frame was changed on the way"))?;
        // the frame's `p` and `of` are the ones sealed in it (GA-380): a relay that changed them ends the session
        if len < PART_HEAD || out[..4] != frame.p.to_be_bytes() || out[4..PART_HEAD] != frame.of.to_be_bytes() {
            return Err(ended("a frame's part was changed on the way"));
        }
        self.expect += 1;
        self.parts.extend_from_slice(&out[PART_HEAD..len]);
        self.of = frame.of;
        self.seen += 1;
        if self.seen < self.of {
            return Ok(None);
        }
        let plain = std::mem::replace(&mut self.parts, Zeroizing::new(Vec::new()));
        self.of = 0;
        self.seen = 0;
        decode(&plain).map(Some)
    }
}

/// A message's text (flag byte and JSON, deflated or not) as JSON.
fn decode(plain: &[u8]) -> Result<Value> {
    let (flag, body) = plain.split_first().ok_or_else(|| ended("a message is empty"))?;
    let json: Zeroizing<Vec<u8>> = match flag {
        0 => Zeroizing::new(body.to_vec()),
        1 => inflate(body)?,
        _ => return Err(ended("a message has a flag this Hersir doesn't know")),
    };
    if json.len() > MAX_MESSAGE {
        return Err(ended("a message is larger than 1 MiB"));
    }
    serde_json::from_slice(&json).map_err(|_| ended("a message isn't JSON"))
}

/// A deflated message's JSON: one whole DEFLATE stream that uses every byte the message carries (GA-380). Bytes after
/// the stream's end (another message the relay glued to it, which would vanish) or a stream cut short end the session,
/// as does one that inflates to over 1 MiB.
fn inflate(body: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    let mut z = flate2::Decompress::new(false);
    let mut out = Zeroizing::new(Vec::with_capacity(body.len().saturating_mul(4).clamp(1024, MAX_MESSAGE + 1)));
    loop {
        if out.len() == out.capacity() {
            let room = (MAX_MESSAGE + 1 - out.len()).min(out.capacity()).max(1);
            out.reserve_exact(room);
        }
        let (read, wrote) = (z.total_in(), z.total_out());
        let at = usize::try_from(read).map_err(|_| ended("a message doesn't inflate"))?;
        let status = z.decompress_vec(&body[at..], &mut out, flate2::FlushDecompress::None)
            .map_err(|_| ended("a message doesn't inflate"))?;
        if out.len() > MAX_MESSAGE {
            return Err(ended("a message is larger than 1 MiB"));
        }
        if status == flate2::Status::StreamEnd {
            break;
        }
        // nothing more came of it, and the stream isn't over: it was cut short
        if z.total_in() == read && z.total_out() == wrote {
            return Err(ended("a message doesn't inflate"));
        }
    }
    if z.total_in() != body.len() as u64 {
        return Err(ended("a message carries more than its text"));
    }
    Ok(out)
}
