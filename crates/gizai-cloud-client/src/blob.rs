//! A file between a host and a device (PROTOCOL.md, *The relay* → *Blobs*; research 3.15 and 5.8; GA-374): a file of up
//! to 100 MB from a device to its host, and a file or an answer over 1 MiB from a host to a device. It goes through R2 with
//! presigned URLs, sealed with the session's blob key, so Hersir Cloud never sees its bytes.
//!
//! - **The key**: `HKDF-SHA256(ikm = the session's handshake hash, info = "hersir-blob" ‖ blob id ‖ salt)`, 32 bytes
//!   (`noise::Session::blob_key`), where the salt is 32 random bytes the sender picks for each file (`upload`, GA-380)
//!   and sends, in base64, in the session message that tells about the blob (`salt`). So each file has its own key, even
//!   when Hersir Cloud gives an id twice, and only the two ends of the session have it. Each side takes a blob id once
//!   in a session (`noise::Session::take_blob_key`).
//! - **The sealed file**: the file cut into chunks of 4 MiB (`CHUNK`), the last one shorter (an empty file is one empty
//!   chunk), each sealed whole with AES-256-GCM, its 16-byte tag after it, one after the other with nothing in between.
//!   Chunk `i` (from 0) has the nonce `flag ‖ 0 0 0 ‖ i` (`i` as 8 bytes, big-endian), where `flag` is 1 for the last
//!   chunk and 0 for the others, and no associated data. So a chunk can't be changed, moved or left out, nor the file cut
//!   short at a chunk's end. Its size is the file's and 16 bytes per chunk (`sealed_len`).
//! - **In the session**: the file's own size and SHA-256 (of its bytes, not the sealed ones), which the receiver checks.
//!
//! `upload` and `download` do the relay's part: `POST /relay/blobs`, the `PUT`, `…/sent`; `…/download`, the `GET`,
//! `DELETE`. Both stream: a file is never all in memory. A relay call is tried up to 3 times while the server asks to
//! wait a few seconds or can't be reached for a moment.
use std::io::{self, Read, Write};

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::api::Api;
use crate::noise::BLOB_SALT;
use crate::util::hex;
use crate::{Error, Result};

/// A chunk's bytes before sealing: 4 MiB.
pub const CHUNK: usize = 4 * 1024 * 1024;
/// AES-GCM's tag, after each sealed chunk.
pub const TAG: usize = 16;
/// The most a file from another device may be: 100 MB (104,857,600 bytes, PROTOCOL.md).
pub const MAX_FILE: u64 = 104_857_600;
/// What a file over `MAX_FILE` is refused with, word for word (research 5.8).
pub const TOO_LARGE: &str = "Files from another device can be up to 100 MB.";
/// The most a host's answer sent as a blob may be (a JSON answer over the session's 1 MiB).
pub const MAX_ANSWER: u64 = 64 << 20;

/// How many chunks a file of `len` bytes is sealed in: at least one.
pub fn chunks(len: u64) -> u64 {
    len.div_ceil(CHUNK as u64).max(1)
}

/// The sealed size of a file of `len` bytes: what `POST /relay/blobs` is told and R2 holds.
pub fn sealed_len(len: u64) -> u64 {
    len + chunks(len) * TAG as u64
}

/// The file's size for a sealed size, when it is one `sealed_len` can make.
pub fn opened_len(sealed: u64) -> Option<u64> {
    let n = sealed.div_ceil(CHUNK as u64 + TAG as u64).max(1);
    let len = sealed.checked_sub(n * TAG as u64)?;
    (sealed_len(len) == sealed).then_some(len)
}

/// Chunk `index`'s nonce: the last chunk's flag, three zero bytes, and the index (big-endian).
fn nonce(index: u64, last: bool) -> [u8; 12] {
    let mut n = [0u8; 12];
    n[0] = u8::from(last);
    n[4..].copy_from_slice(&index.to_be_bytes());
    n
}

fn cipher(key: &[u8; 32]) -> Aes256Gcm {
    Aes256Gcm::new(key.into())
}

/// Reads a file of `len` bytes from `inner` and gives its sealed bytes, chunk by chunk, hashing it on the way.
pub struct SealReader<R: Read> {
    inner: R,
    cipher: Aes256Gcm,
    /// The file's bytes not read yet.
    left: u64,
    index: u64,
    /// The sealed chunk being given, and how much of it went.
    out: Vec<u8>,
    at: usize,
    /// The last chunk is sealed.
    done: bool,
    sha: Sha256,
}

impl<R: Read> SealReader<R> {
    /// Seals the `len` bytes `inner` reads with `key`. Reading more or fewer than `len` bytes from `inner` is an error.
    pub fn new(key: &[u8; 32], len: u64, inner: R) -> SealReader<R> {
        SealReader { inner, cipher: cipher(key), left: len, index: 0, out: Vec::new(), at: 0, done: false, sha: Sha256::new() }
    }

    /// The file's SHA-256 in lowercase hex, once every sealed byte was read.
    pub fn sha256(&self) -> Option<String> {
        (self.done && self.at >= self.out.len()).then(|| hex(&self.sha.clone().finalize()))
    }

    fn next_chunk(&mut self) -> io::Result<()> {
        let take = self.left.min(CHUNK as u64) as usize;
        let mut plain = Zeroizing::new(vec![0u8; take]);
        self.inner.read_exact(&mut plain).map_err(|e| match e.kind() {
            io::ErrorKind::UnexpectedEof => io::Error::new(io::ErrorKind::UnexpectedEof, "the file got shorter while it was sent"),
            _ => e,
        })?;
        self.left -= take as u64;
        let last = self.left == 0;
        if last {
            // a file that grew meanwhile would be sent cut short: refuse it instead
            let mut more = [0u8; 1];
            if self.inner.read(&mut more)? > 0 {
                return Err(io::Error::other("the file got larger while it was sent"));
            }
        }
        self.sha.update(&plain[..]);
        self.out = self.cipher.encrypt(Nonce::from_slice(&nonce(self.index, last)), Payload { msg: &plain, aad: &[] })
            .map_err(|_| io::Error::other("a chunk couldn't be sealed"))?;
        self.at = 0;
        self.index += 1;
        self.done = last;
        Ok(())
    }
}

impl<R: Read> Read for SealReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.at >= self.out.len() {
            if self.done {
                return Ok(0);
            }
            self.next_chunk()?;
        }
        let n = buf.len().min(self.out.len() - self.at);
        buf[..n].copy_from_slice(&self.out[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

/// Seals a whole file in memory (an answer, a test's bytes).
pub fn seal(key: &[u8; 32], bytes: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(sealed_len(bytes.len() as u64) as usize);
    SealReader::new(key, bytes.len() as u64, bytes).read_to_end(&mut out)?;
    Ok(out)
}

/// What an opened blob was: its size and SHA-256 (lowercase hex).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opened {
    pub bytes: u64,
    pub sha256: String,
}

/// Opens the `sealed` bytes `src` gives into `dst`, chunk by chunk: a chunk that was changed, moved or left out, or a
/// file cut short, is `Error::Damaged`, and `dst` may then have the chunks before it.
pub fn open_to(key: &[u8; 32], sealed: u64, src: &mut dyn Read, dst: &mut dyn Write) -> Result<Opened> {
    let len = opened_len(sealed).ok_or_else(|| damaged("its size isn't one a sealed file has"))?;
    let c = cipher(key);
    let n = chunks(len);
    let mut sha = Sha256::new();
    let mut left = len;
    let mut buf = vec![0u8; CHUNK + TAG];
    for index in 0..n {
        let take = left.min(CHUNK as u64) as usize;
        let part = &mut buf[..take + TAG];
        src.read_exact(part).map_err(|e| match e.kind() {
            io::ErrorKind::UnexpectedEof => damaged("it ended too soon"),
            _ => Error::Network(format!("Couldn't download a file from the other computer: {e}")),
        })?;
        let plain = Zeroizing::new(c.decrypt(Nonce::from_slice(&nonce(index, index + 1 == n)), Payload { msg: part, aad: &[] })
            .map_err(|_| damaged("it was changed on the way, or sealed with another key"))?);
        sha.update(&plain[..]);
        dst.write_all(&plain)?;
        left -= take as u64;
    }
    let mut more = [0u8; 1];
    if src.read(&mut more).map_err(|e| Error::Network(e.to_string()))? > 0 {
        return Err(damaged("it is longer than its size"));
    }
    Ok(Opened { bytes: len, sha256: hex(&sha.finalize()) })
}

/// Opens a whole sealed file in memory.
pub fn open(key: &[u8; 32], sealed: &[u8]) -> Result<(Vec<u8>, Opened)> {
    let mut out = Vec::new();
    let opened = open_to(key, sealed.len() as u64, &mut &sealed[..], &mut out)?;
    Ok((out, opened))
}

fn damaged(why: &str) -> Error {
    Error::Damaged(format!("The file from the other computer doesn't open: {why}."))
}

/// A blob sent: its id, the file's size and SHA-256, and the salt its key was made with (base64), which the session
/// message about it carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sent {
    pub blob_id: String,
    pub bytes: u64,
    pub sha256: String,
    pub salt: String,
}

/// A blob's salt as a session message carries it: standard base64 of its 32 bytes.
pub fn salt_text(salt: &[u8; BLOB_SALT]) -> String {
    STANDARD.encode(salt)
}

/// A session message's `salt`: None unless it is base64 of exactly 32 bytes.
pub fn read_salt(text: &str) -> Option<[u8; BLOB_SALT]> {
    STANDARD.decode(text.trim()).ok()?.try_into().ok()
}

/// What `upload`'s `key` answers when the session ended before the blob was sealed.
pub fn session_ended() -> Error {
    Error::Local("The session with the other computer ended: try again.".into())
}

/// What gives `upload` a blob's key from its id and salt: the session's `take_blob_key`.
pub type KeyFor<'a> = dyn Fn(&str, &[u8; BLOB_SALT]) -> Result<Zeroizing<[u8; 32]>> + 'a;

/// Sends a file of `len` bytes, read from `src`, to the device `to` (a host's device, or a device's host) as a blob:
/// `POST /relay/blobs` with its sealed size, the sealed bytes to R2, then `…/sent`. The salt is 32 new random bytes for
/// this file (GA-380); `key` gives the blob's key from its id and the salt (the session's `take_blob_key`), or an error
/// when the session is gone (`session_ended`) or already had that blob id, and then nothing is uploaded. A file over 100
/// MB is refused before anything is sent (`Error::FileTooLarge` with `TOO_LARGE`), as is one the server refuses as too
/// large.
pub fn upload(api: &Api, to: &str, len: u64, src: &mut dyn Read, max: u64, key: &KeyFor<'_>) -> Result<Sent> {
    if len > max {
        return Err(Error::FileTooLarge(TOO_LARGE.into()));
    }
    let salt = crate::util::random::<BLOB_SALT>()?;
    let slot = soon(|| api.create_blob(to, sealed_len(len))).map_err(too_large)?;
    let key = key(&slot.blob_id, &salt)?;
    let mut sealing = SealReader::new(&key, len, src);
    api.put_blob(&slot.url, &slot.headers, sealed_len(len), &mut sealing)?;
    let sha256 = sealing.sha256().ok_or_else(|| Error::Local("The file couldn't be read to its end.".into()))?;
    soon(|| api.blob_sent(&slot.blob_id)).map_err(too_large)?;
    Ok(Sent { blob_id: slot.blob_id, bytes: len, sha256, salt: salt_text(&salt) })
}

/// Tries a relay call up to 3 times while the server asks to wait a little (`429` with `Retry-After` of at most 30
/// seconds: a card's screenshots, each a blob, come quickly one after the other), has an error of its own, or can't be
/// reached for a moment. The daily limit's `429` (until tomorrow) is answered at once.
fn soon<T>(mut f: impl FnMut() -> Result<T>) -> Result<T> {
    let mut left = 3;
    loop {
        match f() {
            Err(e) if left > 1 && passing_soon(&e) => {
                left -= 1;
                std::thread::sleep(e.retry_after().unwrap_or(std::time::Duration::from_secs(1)));
            }
            other => return other,
        }
    }
}

fn passing_soon(e: &Error) -> bool {
    match e {
        Error::SlowDown { retry_after, .. } => retry_after.is_none_or(|w| w.as_secs() <= 30),
        Error::Network(_) => true,
        Error::Server { status, .. } => *status >= 500,
        _ => false,
    }
}

/// The server's 413 as the sentence of research 5.8.
fn too_large(e: Error) -> Error {
    match e {
        Error::FileTooLarge(_) => Error::FileTooLarge(TOO_LARGE.into()),
        e => e,
    }
}

/// Receives blob `blob_id` into `dst`: `…/download`, the `GET` from R2, opened with `key`, and checked against the size
/// and SHA-256 the session gave (`bytes`, `sha256`); then `DELETE`, so the server drops it at once. A blob over `max`
/// bytes is refused before it is downloaded.
pub fn download(api: &Api, blob_id: &str, key: &[u8; 32], bytes: u64, sha256: &str, max: u64, dst: &mut dyn Write) -> Result<Opened> {
    if bytes > max {
        return Err(Error::FileTooLarge(TOO_LARGE.into()));
    }
    let at = soon(|| api.blob_download(blob_id))?;
    if at.bytes != sealed_len(bytes) {
        return Err(damaged("its size isn't the one the other computer gave"));
    }
    let mut src = api.get_blob(&at.url, at.bytes)?;
    let opened = open_to(key, at.bytes, &mut src, dst)?;
    if opened.bytes != bytes || !opened.sha256.eq_ignore_ascii_case(sha256.trim()) {
        return Err(damaged("it isn't the file the other computer sent"));
    }
    // the server deletes it after 24 hours anyway
    if let Err(e) = soon(|| api.delete_blob(blob_id)) {
        eprintln!("hersir: telling Hersir Cloud a file arrived failed: {e}");
    }
    Ok(opened)
}
