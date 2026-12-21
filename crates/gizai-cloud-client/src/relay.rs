//! The relay's calls (PROTOCOL.md, *The relay*; GA-325): pairing a device with a host, the pairs, Reverb's channel
//! authorisation, and the blobs (GA-374: a file between a host and a device, `blob`). Same rules as the rest of the API:
//! `/api/v1`, this computer's token, times in ms, keys in base64. `POST /broadcasting/auth` is beside the API, at the
//! server's root. A host's sealed push to a web device (`POST /push`) is in `push`.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::Result;
use crate::api::{Api, parse};
use crate::util::{pct, shown};

/// `POST /pairings`' answer: a pairing slot of 5 minutes, offered by the host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingSlot {
    pub pairing_id: String,
    pub expires_at: i64,
}

/// What a device sends to join a pairing (`POST /pairings/{id}/join`), and what the host reads back
/// (`GET /pairings/{id}`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Join {
    pub device_id: String,
    pub name: String,
    /// `"desktop"` or `"web"`.
    pub kind: String,
    /// Base64 of 32 bytes each.
    pub box_pub: String,
    pub sign_pub: String,
    /// Base64 of the device's MAC (`pairing::device_mac`), 16 to 64 bytes.
    pub mac: String,
}

/// What the host sends to confirm a pairing (`POST /pairings/{id}/confirm`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Confirm {
    pub host_box_pub: String,
    pub host_sign_pub: String,
    /// Base64 of the host's MAC (`pairing::host_mac`).
    pub mac: String,
    /// Also (device, host): two desktops use each other's projects. Always false for a web device.
    pub both_ways: bool,
}

/// What the device reads once the host confirmed (`GET /pairings/{id}/confirmation`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Confirmation {
    pub host_id: String,
    pub host_box_pub: String,
    pub host_sign_pub: String,
    pub mac: String,
}

/// `POST /pairings/requests`' answer (HT-148): a signed-in phone's request to one of the account's computers, which
/// waits 2 minutes for its answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestSlot {
    pub id: String,
    pub expires_at: i64,
}

/// A phone's request as the computer it asks reads it (`GET /pairings/requests/{id}`): the phone's id, name and its two
/// public keys (base64 of 32 bytes each), and when it ends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingRequest {
    #[serde(default)]
    pub id: String,
    pub phone_device_id: String,
    pub phone_name: String,
    pub phone_x25519_pub: String,
    pub phone_ed25519_pub: String,
    #[serde(default)]
    pub expires_at: i64,
}

/// A pair this device is in, as host or as device (`GET /pairs`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pair {
    pub host_id: String,
    pub device_id: String,
    #[serde(default)]
    pub created_at: i64,
}

/// `POST /broadcasting/auth`'s answer: what `pusher:subscribe` sends along.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelAuth {
    /// `<key>:<signature>`.
    pub auth: String,
    /// A presence channel's member data, as a JSON text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_data: Option<String>,
}

impl std::fmt::Debug for ChannelAuth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChannelAuth").field("auth", &format_args!("•••")).field("channel_data", &self.channel_data).finish()
    }
}

/// `POST /relay/blobs`' answer: where to send a blob's sealed bytes (one `PUT` with exactly `headers`, within an hour).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlobSlot {
    pub blob_id: String,
    pub url: String,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    pub expires_at: i64,
}

impl std::fmt::Debug for BlobSlot {
    // Not the URL's query: it is the upload's key.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BlobSlot").field("blob_id", &self.blob_id).field("url", &shown(&self.url)).field("headers", &self.headers.keys())
            .field("expires_at", &self.expires_at).finish()
    }
}

/// `POST /relay/blobs/{id}/download`'s answer: where the receiver gets the sealed bytes, and their size.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlobAt {
    pub url: String,
    pub bytes: u64,
    pub expires_at: i64,
}

impl std::fmt::Debug for BlobAt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BlobAt").field("url", &shown(&self.url)).field("bytes", &self.bytes).field("expires_at", &self.expires_at).finish()
    }
}

impl Api {
    /// `POST /pairings` (host): a pairing slot of 5 minutes. `Error::PlanRequired` without an active plan.
    pub fn create_pairing(&self) -> Result<PairingSlot> {
        self.send("POST", "/pairings", Some(&json!({}))).and_then(parse)
    }

    /// `POST /pairings/{id}/join` (device): this device's name, kind, keys and MAC. `Error::NotFound` when the pairing
    /// expired, was joined, confirmed or cancelled.
    pub fn join_pairing(&self, pairing_id: &str, join: &Join) -> Result<()> {
        self.send("POST", &format!("/pairings/{}/join", pct(pairing_id.trim())), Some(&json!(join))).map(drop)
    }

    /// `GET /pairings/{id}` (host): what the device that joined sent. `Error::NotFound` before anyone joined.
    pub fn joined_pairing(&self, pairing_id: &str) -> Result<Join> {
        self.send("GET", &format!("/pairings/{}", pct(pairing_id.trim())), None).and_then(parse)
    }

    /// `POST /pairings/{id}/confirm` (host): the host's keys and MAC; makes the pair (both ways when asked).
    pub fn confirm_pairing(&self, pairing_id: &str, confirm: &Confirm) -> Result<()> {
        self.send("POST", &format!("/pairings/{}/confirm", pct(pairing_id.trim())), Some(&json!(confirm))).map(drop)
    }

    /// `GET /pairings/{id}/confirmation` (the device that joined): the host's keys and MAC. `Error::NotFound` before the
    /// host confirmed.
    pub fn pairing_confirmation(&self, pairing_id: &str) -> Result<Confirmation> {
        self.send("GET", &format!("/pairings/{}/confirmation", pct(pairing_id.trim())), None).and_then(parse)
    }

    /// `DELETE /pairings/{id}` (the host, or the device that joined): cancels it.
    pub fn cancel_pairing(&self, pairing_id: &str) -> Result<()> {
        self.send("DELETE", &format!("/pairings/{}", pct(pairing_id.trim())), None).map(drop)
    }

    /// `POST /pairings/requests` (HT-148, a signed-in phone): asks the account's computer `host_device_id` to add this
    /// device, with its two public keys; the computer hears `pairing.requested`. `Error::Server` 404 `no_such_device` when
    /// it isn't one of the account's computers, 409 `offline` when it isn't online.
    pub fn request_pairing(&self, host_device_id: &str, phone_x25519_pub: &str, phone_ed25519_pub: &str) -> Result<RequestSlot> {
        let body = json!({
            "host_device_id": host_device_id.trim().to_ascii_lowercase(), "phone_x25519_pub": phone_x25519_pub,
            "phone_ed25519_pub": phone_ed25519_pub,
        });
        self.send("POST", "/pairings/requests", Some(&body)).and_then(parse)
    }

    /// `GET /pairings/requests/{id}` (the computer asked): the phone's id, name and keys. `Error::Server` 410 `expired`
    /// after its 2 minutes; `Error::NotFound` for another computer's request, or one answered already.
    pub fn pairing_request(&self, id: &str) -> Result<PairingRequest> {
        self.send("GET", &format!("/pairings/requests/{}", pct(id.trim())), None).and_then(parse)
    }

    /// `POST /pairings/requests/{id}/answer` (the computer asked): Add (`accept` true) makes the pair (this computer, the
    /// phone), as a confirmed pairing does; either way the phone hears `pairing.answered`. 410 `expired` after its 2 minutes.
    pub fn answer_pairing_request(&self, id: &str, accept: bool) -> Result<()> {
        self.send("POST", &format!("/pairings/requests/{}/answer", pct(id.trim())), Some(&json!({ "accept": accept }))).map(drop)
    }

    /// `GET /pairs`: the pairs this device is in, as host or as device, oldest first.
    pub fn pairs(&self) -> Result<Vec<Pair>> {
        self.send("GET", "/pairs", None).and_then(parse)
    }

    /// `DELETE /pairs/{host_id}/{device_id}` (the host or the device of that pair): the other direction, if any, stays.
    pub fn remove_pair(&self, host_id: &str, device_id: &str) -> Result<()> {
        self.send("DELETE", &format!("/pairs/{}/{}", pct(host_id.trim()), pct(device_id.trim())), None).map(drop)
    }

    /// `POST /broadcasting/auth`: Reverb's signature for this connection (`socket_id`) to subscribe to `channel_name`.
    pub fn channel_auth(&self, socket_id: &str, channel_name: &str) -> Result<ChannelAuth> {
        let body = json!({ "socket_id": socket_id, "channel_name": channel_name });
        self.send("POST", "/broadcasting/auth", Some(&body)).and_then(parse)
    }

    /// `POST /relay/blobs` (sender): a blob for the device `to` (paired either way), of `bytes` sealed bytes.
    /// `Error::FileTooLarge` over 100 MB and 1%, `Error::SlowDown` past 2 GB a day, `Error::PlanRequired` without a plan.
    pub fn create_blob(&self, to: &str, bytes: u64) -> Result<BlobSlot> {
        self.send("POST", "/relay/blobs", Some(&json!({ "to": to.trim().to_ascii_lowercase(), "bytes": bytes }))).and_then(parse)
    }

    /// `POST /relay/blobs/{id}/sent` (sender): the upload is done, and the receiver may download it now.
    pub fn blob_sent(&self, blob_id: &str) -> Result<()> {
        self.send("POST", &format!("/relay/blobs/{}/sent", pct(blob_id.trim())), Some(&json!({}))).map(drop)
    }

    /// `POST /relay/blobs/{id}/download` (receiver): where to get it. `Error::NotFound` before `sent`, after `DELETE` and
    /// after 24 hours.
    pub fn blob_download(&self, blob_id: &str) -> Result<BlobAt> {
        self.send("POST", &format!("/relay/blobs/{}/download", pct(blob_id.trim())), Some(&json!({}))).and_then(parse)
    }

    /// `DELETE /relay/blobs/{id}` (receiver): it arrived, so the server deletes it at once.
    pub fn delete_blob(&self, blob_id: &str) -> Result<()> {
        self.send("DELETE", &format!("/relay/blobs/{}", pct(blob_id.trim())), None).map(drop)
    }
}
