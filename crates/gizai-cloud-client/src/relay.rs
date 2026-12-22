//! The relay's calls (PROTOCOL.md, *The relay*; GA-325): Reverb's channel authorisation and the blobs (GA-374: a file
//! between a host and a device, `blob`). HT-176: any two devices of one account that aren't removed may use them; there
//! are no pairs or pairings any more. Same rules as the rest of the API:
//! `/api/v1`, this computer's token, times in ms, keys in base64. `POST /broadcasting/auth` is beside the API, at the
//! server's root. A host's sealed push to a web device (`POST /push`) is in `push`.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::Result;
use crate::api::{Api, parse};
use crate::util::{pct, shown};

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
    /// `POST /broadcasting/auth`: Reverb's signature for this connection (`socket_id`) to subscribe to `channel_name`.
    pub fn channel_auth(&self, socket_id: &str, channel_name: &str) -> Result<ChannelAuth> {
        let body = json!({ "socket_id": socket_id, "channel_name": channel_name });
        self.send("POST", "/broadcasting/auth", Some(&body)).and_then(parse)
    }

    /// `POST /relay/blobs` (sender): a blob for the device `to` (another device of the account), of `bytes` sealed bytes.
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
