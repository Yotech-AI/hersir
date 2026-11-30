//! GA-374 QA: a file between a host and a device, sealed as PROTOCOL.md (*The relay* → *Blobs*) has it (`blob`): 4 MiB
//! chunks, each sealed whole with AES-256-GCM and its tag after it, the nonce `last ‖ 0 0 0 ‖ index (8 bytes, big-endian)`
//! and no associated data. The PWA seals and opens with WebCrypto, so the layout is checked against AES-GCM itself. A
//! chunk changed, moved or left out, a file cut short at a chunk's end, a longer file and another key never open.
use std::io::Read;

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use gizai_cloud_client::Error;
use gizai_cloud_client::blob::{self, CHUNK, MAX_ANSWER, MAX_FILE, SealReader, TAG, TOO_LARGE};
use sha2::{Digest, Sha256};

const KEY: [u8; 32] = [7u8; 32];

fn bytes(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 31 % 251) as u8).collect()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn damaged(r: gizai_cloud_client::Result<(Vec<u8>, blob::Opened)>) -> bool {
    matches!(r, Err(Error::Damaged(_)))
}

#[test]
fn the_limits_and_the_sentence_are_protocol_mds() {
    assert_eq!(CHUNK, 4 * 1024 * 1024);
    assert_eq!(TAG, 16);
    assert_eq!(MAX_FILE, 104_857_600);
    assert_eq!(MAX_ANSWER, 64 * 1024 * 1024);
    assert_eq!(TOO_LARGE, "Files from another device can be up to 100 MB.");
}

#[test]
fn a_sealed_file_is_its_size_and_16_bytes_a_chunk_and_an_empty_file_is_one_chunk() {
    let c = CHUNK as u64;
    for (len, chunks) in [(0, 1), (1, 1), (c - 1, 1), (c, 1), (c + 1, 2), (2 * c, 2), (2 * c + 5, 3), (MAX_FILE, 25)] {
        assert_eq!(blob::chunks(len), chunks, "{len}");
        assert_eq!(blob::sealed_len(len), len + chunks * 16, "{len}");
        assert_eq!(blob::opened_len(blob::sealed_len(len)), Some(len), "{len}");
    }
    // the most the server takes is 100 MB and 1% sealed: a 100 MB file fits
    assert!(blob::sealed_len(MAX_FILE) <= 105_906_176);
    // a size no sealed file has
    for sealed in [0, 15, c + 16 + 1 + 15] {
        assert_eq!(blob::opened_len(sealed), None, "{sealed}");
    }
}

#[test]
fn each_chunk_is_aes_256_gcm_with_the_last_flag_three_zero_bytes_and_its_index_as_nonce() {
    let file = bytes(2 * CHUNK + 1000);
    let sealed = blob::seal(&KEY, &file).unwrap();
    assert_eq!(sealed.len() as u64, blob::sealed_len(file.len() as u64));
    let c = Aes256Gcm::new((&KEY).into());
    let mut at = 0;
    for (i, part) in file.chunks(CHUNK).enumerate() {
        let last = i == 2;
        let mut nonce = [0u8; 12];
        nonce[0] = u8::from(last);
        nonce[4..].copy_from_slice(&(i as u64).to_be_bytes());
        let want = c.encrypt(Nonce::from_slice(&nonce), Payload { msg: part, aad: &[] }).unwrap();
        assert_eq!(want.len(), part.len() + TAG);
        assert_eq!(&sealed[at..at + want.len()], &want[..], "chunk {i}");
        at += want.len();
    }
    assert_eq!(at, sealed.len(), "nothing between or after the chunks");
}

#[test]
fn a_file_opens_to_its_bytes_and_sha256_at_every_size_around_a_chunk() {
    for len in [0, 1, 1000, CHUNK - 1, CHUNK, CHUNK + 1, 2 * CHUNK + 5] {
        let file = bytes(len);
        let sealed = blob::seal(&KEY, &file).unwrap();
        let (opened, o) = blob::open(&KEY, &sealed).unwrap();
        assert_eq!(opened, file, "{len}");
        assert_eq!(o.bytes, len as u64);
        assert_eq!(o.sha256, hex(&Sha256::digest(&file)), "the file's own SHA-256, not the sealed bytes'");
        // the sealing reader gives the same SHA-256 once read to its end, and none before
        let mut r = SealReader::new(&KEY, len as u64, &file[..]);
        let mut first = [0u8; 1];
        r.read_exact(&mut first).unwrap();
        assert_eq!(r.sha256(), None, "not before the end");
        let mut rest = vec![];
        r.read_to_end(&mut rest).unwrap();
        assert_eq!(r.sha256(), Some(o.sha256.clone()), "{len}");
    }
}

#[test]
fn a_changed_moved_left_out_or_added_chunk_and_another_key_never_open() {
    let file = bytes(3 * CHUNK + 10);
    let sealed = blob::seal(&KEY, &file).unwrap();
    let whole = CHUNK + TAG;
    // one bit changed, in a chunk or in its tag
    for at in [0, CHUNK + 3, whole + 17, sealed.len() - 1] {
        let mut s = sealed.clone();
        s[at] ^= 1;
        assert!(damaged(blob::open(&KEY, &s)), "byte {at}");
    }
    // two chunks swapped
    let mut s = sealed.clone();
    let (a, b) = s.split_at_mut(whole);
    a.swap_with_slice(&mut b[..whole]);
    assert!(damaged(blob::open(&KEY, &s)));
    // cut short at a chunk's end: the chunk before the end isn't the last one
    assert!(damaged(blob::open(&KEY, &sealed[..3 * whole])));
    assert!(damaged(blob::open(&KEY, &sealed[..whole])));
    // a chunk left out in the middle
    let mut s = sealed[..whole].to_vec();
    s.extend_from_slice(&sealed[2 * whole..]);
    assert!(damaged(blob::open(&KEY, &s)));
    // a byte more
    let mut s = sealed.clone();
    s.push(0);
    assert!(damaged(blob::open(&KEY, &s)));
    // another key
    assert!(damaged(blob::open(&[8u8; 32], &sealed)));
    // and the right key still opens it
    assert_eq!(blob::open(&KEY, &sealed).unwrap().0, file);
}

#[test]
fn a_file_that_gets_shorter_or_larger_while_it_is_sent_is_refused() {
    let file = bytes(CHUNK + 10);
    // the source has fewer bytes than the size given
    let mut r = SealReader::new(&KEY, file.len() as u64 + 5, &file[..]);
    let e = r.read_to_end(&mut vec![]).unwrap_err();
    assert!(e.to_string().contains("shorter"), "{e}");
    // the source has more
    let mut r = SealReader::new(&KEY, file.len() as u64 - 5, &file[..]);
    let e = r.read_to_end(&mut vec![]).unwrap_err();
    assert!(e.to_string().contains("larger"), "{e}");
}
