//! Hersir on your other computers (GA-325; research 3.11 to 3.13, 3.15 and 5.8; PROTOCOL.md, *The relay*): the connection,
//! pairing and the encrypted session. A project lives on its **host**, the computer that made it; another computer's
//! Hersir pairs with that host and sends the host's own commands through Hersir Cloud, end to end encrypted.
//!
//! - **The switch** *Use from other devices* (`remote_on`, a this-computer setting, off by default) tells Hersir Cloud
//!   (`PUT /devices/me`), and only while it is on does this computer answer its devices' sessions. Off: its sessions end
//!   with `bye` `remote_off`. The tray has it too.
//! - **Keep-awake**: while the switch is on, Hersir asks the system to keep this computer awake (not its screen), unless
//!   *Keep PC awake* (`remote_keep_awake`) is off; it is on by default on a computer without a battery (question 21).
//! - **The doorbell** (`doorbell`): one connection to Reverb while signed in, on `private-account.<user>` and
//!   `presence-account.<user>`, which say which devices are online, and each session's `private-remote.<host>.<device>`.
//! - **Pairing** (`pairing`): on a host, *Connect a phone* shows a QR code that renews itself and a code; a phone scans it
//!   and is kept at once (HT-174), a device types the code (`host_pair`) and is added; the MACs keep Hersir Cloud from
//!   putting its own keys in between. Two desktops pair both ways at once. Each side asks Hersir Cloud every 3 seconds
//!   while it waits for the other, since Reverb's events are only hints (GA-383).
//! - **Sessions** (`noise`): Noise KK in `client-m` frames; a changed, replayed or reordered frame, a removed device, the
//!   switch turned off or 12 hours end one. A call to a host that is off is refused at once ("PC is offline."), never
//!   queued (question 20).
//! - **What a device may do** (`dispatch`, GA-373): a host runs a device's call when its allowlist and the device's
//!   scope allow it, as if it was clicked there, and keeps the device's writes for 30 days.
//! - **The desktop as a device** (`forward`, GA-373): while the window shows another host (`host_select`), its
//!   commands go to that host and the host's events come back to it (`events`); the window's own commands stay here.
//! - **Files** (`files`, GA-374): a device's files go to its host as blobs (up to 100 MB, kept 24 hours there), and a
//!   host's files and answers over 1 MiB come back as blobs.
//! - **The host's directory** (`directory`, GA-374): its projects, no data, kept on the device for the rail, an offline
//!   host's page and the project form's note (`repo_elsewhere`); *Tell me when PC is back* (`host_notify_when_back`).
//! - **Pushes to the phone** (`push`, GA-399): when the Chief asks, answers or waits for your OK, a host sends each paired
//!   web device with push on that isn't connected a push sealed with their push key (`POST /push`); the device turns it on
//!   and off with `remote_push_set`, and HT-154 its switches per kind with `remote_push_kinds`.
//!
//! Each change goes to the window as `remote-changed` (this computer as a host: `RemoteStatus`) and `hosts-changed` (the
//! hosts this computer uses: `Host`s). Usable without a Tauri app (tests): the doorbell starts with `start`, and a test
//! points it at the fake Hersir Cloud through `cloud::Cloud::set_config` (Reverb is on the fake's own port).
pub mod check_web;
pub mod directory;
pub mod dispatch;
pub mod doorbell;
pub mod events;
pub mod files;
pub mod forward;
pub mod noise;
pub mod pairing;
pub mod push;

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use gizai_core::{ids, settings};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::AppState;
use crate::runs::Note;

/// This computer's settings (`scope::THIS_COMPUTER`): the switch…
pub const ON_KEY: &str = "remote_on";
/// …keep-awake (None: the default, by battery)…
pub const KEEP_AWAKE_KEY: &str = "remote_keep_awake";
/// …and the host the window showed last (GA-373).
pub const LAST_HOST_KEY: &str = "remote_last_host";

/// The session's app string: `hersir-desktop 0.22.0`, this Hersir's version, which the other side checks against its
/// `MIN_VERSION`.
pub fn app_string(st: &AppState) -> String {
    format!("hersir-desktop {}", this_version(st))
}

/// This Hersir's version as its sessions say it and check it: its own, or a test's (`Remote::set_app_version`).
pub(crate) fn this_version(st: &AppState) -> String {
    lock(&st.remote.app_version).clone().unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string())
}

/// The oldest Hersir on the other side of a session that this one talks to: 0.22.0, the first with GA-380's session
/// (each part's place sealed in its frame, and blob keys with a salt). An older one passed 0.21.0's check and then
/// couldn't talk (GA-386). A host older than this, or a host whose `min_device` this Hersir is older than, shows "Update
/// Hersir on PC to use it from here." (`old_version`); a host answers an older device's session with its `min_device`,
/// so the device says so, and keeps no session for it.
pub const MIN_VERSION: &str = "0.22.0";

// ---- the refusals, word for word (research 5.8), with the host's own name ----

pub const TURN_ON_FIRST: &str = "Turn on Use from other devices first.";
pub const SIGN_IN_FIRST: &str = "Sign in to Hersir Cloud first: Hersir Cloud above.";
pub const NO_PLAN: &str = "Use from other devices needs a Hersir Cloud plan: choose one on the account page.";

pub fn expired(host: &str) -> String {
    format!("That code has expired: show a new one on {host}.")
}

pub fn removed(host: &str) -> String {
    format!("This device was removed from {host}.")
}

pub fn offline(host: &str) -> String {
    format!("{host} is offline.")
}

pub fn remote_off(host: &str) -> String {
    format!("Remote use is off on {host}.")
}

pub fn old_version(host: &str) -> String {
    format!("Update Hersir on {host} to use it from here.")
}

pub fn went_offline(host: &str) -> String {
    format!("{host} went offline before it answered. Check on {host} whether it was done.")
}

pub fn unknown_command(host: &str) -> String {
    format!("Update Hersir on {host} to do this from here.")
}

// ---- what the window gets (research 5.8's contract) ----

/// A device paired with this host (`RemoteDevice`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteDevice {
    pub id: String,
    pub name: String,
    /// "desktop" or "web".
    pub kind: String,
    /// "full" (everything a remote device may) or "board" (board and chat only).
    pub scope: String,
    pub connected: bool,
    pub last_seen_at: Option<i64>,
    pub paired_at: i64,
    pub push: bool,
}

/// Why *Use from other devices* can't work now: "signed_out", "plan", "offline" (Hersir Cloud can't be reached) or
/// "web_mismatch" (app.hersir.dev serves files that aren't in a signed release: the daily check, `check_web`, GA-401).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    pub kind: String,
    pub message: String,
}

/// Settings → Hersir Cloud → Use from other devices (`RemoteStatus`). `pairing` (beyond 5.8's type) is the pairing this
/// host offers now, so the window hears when a device joins it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteStatus {
    pub on: bool,
    pub keep_awake: bool,
    pub signed_in: bool,
    pub plan: bool,
    pub devices: Vec<RemoteDevice>,
    pub problem: Option<Problem>,
    pub pairing: Option<Pairing>,
    /// HT-148: a signed-in phone's request this computer asks about now ("Add iPhone to PC?"), the first that came of
    /// those that wait.
    pub request: Option<PairRequest>,
}

/// HT-148: a signed-in phone asks this computer to add it (`pairing.requested`): its id and name, the two numbers it shows
/// too (`gizai_cloud_client::pairing::pairing_numbers`, three digits each) and when its 2 minutes end.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairRequest {
    pub id: String,
    pub device_id: String,
    pub name: String,
    pub numbers: [String; 2],
    pub expires_at: i64,
}

/// A device that joined a pairing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Joined {
    pub device_id: String,
    pub name: String,
    pub kind: String,
}

/// A pairing a host offers (`Pairing`): the QR code's link, the code to type, until when, and the device that joined.
/// `problem` (beyond 5.8's type): why it ended (a code that didn't match), so the window can offer a new one. HT-174:
/// `renew_at`, when the window asks for a new slot (`remote_pair_renew`), shortly before this one runs out; `connected`,
/// the device that joined was a phone with a matching MAC and is kept already (*Phone connected*, with no Add).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pairing {
    pub pairing_id: String,
    pub qr: String,
    pub code: String,
    pub expires_at: i64,
    pub renew_at: i64,
    pub joined: Option<Joined>,
    pub problem: Option<String>,
    pub connected: bool,
}

/// A project in a host's directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostProject {
    pub id: String,
    pub key: String,
    pub name: String,
    pub color: Option<String>,
    pub repo_url: Option<String>,
}

/// A host this computer uses (`Host`); this computer first, as "this".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Host {
    pub id: String,
    pub name: String,
    /// "this", "connected", "connecting", "offline", "remote_off", "old_version" or "removed".
    pub state: String,
    pub offline_since: Option<i64>,
    pub inbox: usize,
    pub projects: Vec<HostProject>,
    pub message: Option<String>,
}

/// `remote_set`'s changes (its argument `s`): each field that is set.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteChange {
    pub on: Option<bool>,
    pub keep_awake: Option<bool>,
}

// ---- where Reverb is ----

/// Reverb: the socket's address (`https://cloud.hersir.dev`, from which `wss://…/app/<key>` is made) and its app key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relay {
    pub url: String,
    pub key: String,
}

impl Relay {
    /// Hersir Cloud's own Reverb, at `server` (the cloud config's), with `HERSIR_CLOUD_REVERB_URL` and
    /// `HERSIR_CLOUD_REVERB_KEY` in their place in a debug build (a Hersir Cloud run locally, whose Reverb has a port and
    /// key of its own). A release build never reads them.
    pub fn for_server(server: &str) -> Relay {
        let r = Relay { url: server.to_string(), key: gizai_cloud_client::pusher::APP_KEY.to_string() };
        #[cfg(debug_assertions)]
        {
            let set = |name: &str| gizai_agents::env::var(name).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
            Relay { url: set("HERSIR_CLOUD_REVERB_URL").unwrap_or(r.url), key: set("HERSIR_CLOUD_REVERB_KEY").unwrap_or(r.key) }
        }
        #[cfg(not(debug_assertions))]
        {
            r
        }
    }
}

// ---- in memory ----

/// Remote in memory: Reverb's address, what the doorbell knows, the sessions, keep-awake and what sets the tray's item.
#[derive(Default)]
pub struct Remote {
    /// None: `Relay::for_server` of the cloud config at first use.
    relay: Mutex<Option<Relay>>,
    pub(crate) live: Mutex<Live>,
    /// Woken when a session, an answer or a pairing moves.
    pub(crate) moved: Condvar,
    awake: Mutex<Awake>,
    /// Whether this computer has a battery; None until asked (a test may set it).
    battery: Mutex<Option<bool>>,
    pub(crate) door: Mutex<Option<doorbell::Door>>,
    /// Sets the tray item's text; None without a tray (tests, or Linux without libayatana-appindicator).
    tray: OnceLock<TrayText>,
    /// What a host runs for a device's call (GA-373, `dispatch`); None: every call is refused as unknown.
    handler: Mutex<Option<Handler>>,
    /// This computer as a host: the events its devices watch, and those that wait for them (GA-373, `events`).
    pub(crate) events: Mutex<events::Queues>,
    /// When the uploads older than 24 hours were last deleted (GA-374, `files::sweep_uploads`).
    swept: Mutex<Option<Instant>>,
    /// Held while the list of devices Hersir Cloud still has to hear were removed changes (GA-380,
    /// `pairing::UNPAIR_KEY`).
    pub(crate) unpairing: Mutex<()>,
    /// Tests: the version this Hersir's sessions say it runs instead of its own (`set_app_version`, GA-386).
    app_version: Mutex<Option<String>>,
    /// Held while the check of app.hersir.dev runs (GA-401, `check_web`), so there is one at a time.
    pub(crate) web_checking: Mutex<()>,
    /// Tests: where that check reads instead of app.hersir.dev and GitHub (`set_web_places`).
    pub(crate) web_places: Mutex<Option<gizai_agents::web_check::Places>>,
    /// When each device last got a push of each kind (GA-399, `push::EVERY`).
    pub(crate) pushed: Mutex<HashMap<(String, push::PushKind), Instant>>,
}

/// Sets the tray item's text (`tray_item` makes it). A function rather than the item itself, so `AppState` holds nothing
/// of Tauri's window runtime: a `tauri::menu::MenuItem<Wry>` there (dropped, or its `set_text`) linked that runtime's
/// Windows code into every test program that builds an `AppState`, and its imports from comctl32 (SetWindowSubclass,
/// RemoveWindowSubclass, DefSubclassProc) need the Common Controls v6 manifest, which the test programs didn't have:
/// they didn't start on Windows (0xc0000139, STATUS_ENTRYPOINT_NOT_FOUND). Those in tests/ have it since GA-376
/// (build.rs); the library's own unit tests still don't. The same holds for `app.emit`, which `AppState::notify` keeps
/// out of it.
pub type TrayText = Box<dyn Fn(&'static str) + Send + Sync>;

/// What a host runs for a device's call: its answer, or the refusal's sentence and kind ("refused", "host_only",
/// "unknown" or "failed").
pub type Handler = Arc<dyn Fn(&AppState, &Caller, &str, &Value) -> Result<Value, (String, String)> + Send + Sync>;

/// The device a call came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caller {
    pub device_id: String,
    pub name: String,
    /// "full" or "board".
    pub scope: String,
}

#[derive(Default)]
struct Awake {
    /// The thread that holds the system's keep-awake request (Windows ties it to the thread that asked), and what it was
    /// told last.
    thread: Option<std::sync::mpsc::Sender<bool>>,
    held: bool,
    /// Tests: only remember whether it would be held (`hold_for_tests`), never ask the system.
    test: Option<bool>,
}

/// What the doorbell and the sessions know now.
#[derive(Default)]
pub(crate) struct Live {
    /// Reverb's connection is up.
    pub connected: bool,
    /// The last try to reach Hersir Cloud's Reverb failed.
    pub unreachable: bool,
    /// The account's devices in the presence channel: id → (name, kind, remote_on as it subscribed).
    pub online: HashMap<String, Member>,
    /// When a device left presence (ms), while it is away.
    pub offline_since: HashMap<String, i64>,
    /// The pairing this host offers.
    pub host_pairing: Option<pairing::HostPairing>,
    /// The pairings whose `pairing.joined` came, the newest last (at most `pairing::HEARD_KEPT`): whether a pairing's
    /// event came after the asking found its device (GA-383).
    pub heard_joined: VecDeque<String>,
    /// The pairing this device joined, while it waits for the host.
    pub device_pairing: Option<pairing::DevicePairing>,
    /// HT-148: the signed-in phones' requests this computer asks about, the first that came first.
    pub requests: Vec<pairing::PhoneRequest>,
    /// This computer as a host: a session per device.
    pub host_sessions: HashMap<String, noise::HostSession>,
    /// This computer as a device: a session per host.
    pub device_sessions: HashMap<String, noise::DeviceSession>,
    /// Hosts this device can't use now, and why: "removed", "remote_off", "old_version" or "offline" (a session that
    /// didn't start in 10 seconds), with when.
    pub marks: HashMap<String, (String, i64)>,
    /// What the doorbell sends next.
    pub outbox: Vec<doorbell::Out>,
    /// This computer as a device: the host the window shows (`host_select`, GA-373), whose commands and events it
    /// forwards; None: this computer's own.
    pub shown: Option<String>,
    /// Hosts to tell about once they are back (*Tell me when PC is back*, GA-374).
    pub notify_back: HashSet<String>,
}

impl Live {
    /// Since when (ms) a device or host has been out of presence, when presence said it left and it isn't back.
    pub(crate) fn away_since(&self, id: &str) -> Option<i64> {
        if self.online.contains_key(id) { None } else { self.offline_since.get(id).copied() }
    }
}

/// Whether a device is connected to this host now: it has a session here and hasn't left presence. One that left keeps
/// its session for a moment (`noise::AWAY_GRACE`), but isn't connected.
pub(crate) fn connected(live: &Live, device_id: &str) -> bool {
    live.host_sessions.get(device_id).is_some_and(|s| s.is_up()) && live.away_since(device_id).is_none()
}

/// A device in the presence channel.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Member {
    pub name: String,
    pub kind: String,
    pub remote_on: bool,
}

pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl Remote {
    /// Where Reverb is.
    pub fn relay(&self, st: &AppState) -> Relay {
        if let Some(r) = lock(&self.relay).clone() {
            return r;
        }
        Relay::for_server(&st.cloud.config().server)
    }

    /// Points the doorbell at another Reverb (tests: a fake one that isn't on the fake Hersir Cloud's port).
    pub fn set_relay(&self, relay: Relay) {
        *lock(&self.relay) = Some(relay);
    }

    /// Tests: this computer has a battery or not, whatever the system says.
    pub fn set_battery(&self, battery: bool) {
        *lock(&self.battery) = Some(battery);
    }

    /// Tests: this Hersir's sessions say it runs `version` ("0.21.0") in their app string, and check it against the other
    /// side's `min_device`, as a Hersir of that version would (GA-386): one of two Hersirs of the same build made older.
    pub fn set_app_version(&self, version: &str) {
        *lock(&self.app_version) = Some(version.trim().to_string());
    }

    /// Tests: the check of app.hersir.dev (GA-401, `check_web::check`) reads the PWA at `places.web`, a release's files
    /// at `places.builds` and checks signatures with the keys in `places.signers` (a local server's fake release, signed
    /// with a throwaway key).
    pub fn set_web_places(&self, places: gizai_agents::web_check::Places) {
        *lock(&self.web_places) = Some(places);
    }

    /// Tests: keep-awake is only remembered, never asked of the system (`awake_held` says whether it would be held).
    pub fn hold_for_tests(&self) {
        lock(&self.awake).test = Some(false);
    }

    /// Whether this computer is kept awake now.
    pub fn awake_held(&self) -> bool {
        let a = lock(&self.awake);
        a.test.unwrap_or(a.held)
    }

    /// What a host runs for its devices' calls (GA-373's allowlist).
    pub fn set_handler(&self, handler: Handler) {
        *lock(&self.handler) = Some(handler);
    }

    pub(crate) fn handler(&self) -> Option<Handler> {
        lock(&self.handler).clone()
    }

    /// Whether Reverb's connection is up now.
    pub fn connected(&self) -> bool {
        lock(&self.live).connected
    }
}

// ---- this computer's settings ----

/// Whether *Use from other devices* is on.
pub fn is_on(st: &AppState) -> bool {
    settings::get::<bool>(&st.db, ON_KEY).ok().flatten().unwrap_or(false)
}

/// Whether this computer has a battery: asked of the system once.
pub fn has_battery(st: &AppState) -> bool {
    let mut b = lock(&st.remote.battery);
    *b.get_or_insert_with(battery)
}

/// Whether keep-awake is on: the setting, else on without a battery and off on a laptop (question 21).
pub fn keep_awake(st: &AppState) -> bool {
    match settings::get::<Option<bool>>(&st.db, KEEP_AWAKE_KEY).ok().flatten().flatten() {
        Some(k) => k,
        None => !has_battery(st),
    }
}

/// The host the window showed last (GA-373's `host_select`).
pub fn last_host(st: &AppState) -> Option<String> {
    settings::get::<Option<String>>(&st.db, LAST_HOST_KEY).ok().flatten().flatten()
}

/// Keeps it (GA-373's `host_select`).
pub fn set_last_host(st: &AppState, host: Option<&str>) -> Result<(), String> {
    settings::set(&st.db, LAST_HOST_KEY, &host).map_err(|e| e.to_string())
}

/// Whether this computer runs on a battery now or can: a laptop.
fn battery() -> bool {
    #[cfg(target_os = "linux")]
    {
        let Ok(dir) = std::fs::read_dir("/sys/class/power_supply") else { return false };
        dir.flatten().any(|e| {
            let p = e.path();
            let kind = std::fs::read_to_string(p.join("type")).unwrap_or_default();
            // a mouse's or a headset's battery has the scope Device
            let scope = std::fs::read_to_string(p.join("scope")).unwrap_or_default();
            kind.trim() == "Battery" && scope.trim() != "Device"
        })
    }
    #[cfg(target_os = "macos")]
    {
        gizai_agents::os::command("pmset").args(["-g", "batt"]).output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("InternalBattery"))
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
        // SAFETY: GetSystemPowerStatus fills the struct it is given.
        let mut s: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
        if unsafe { GetSystemPowerStatus(&mut s) } == 0 {
            return false;
        }
        // 128: no system battery; 255: unknown
        s.BatteryFlag != 128 && s.BatteryFlag != 255
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    {
        false
    }
}

/// Holds or lets go of the system's keep-awake request, as the switch and keep-awake say.
pub fn apply_awake(st: &AppState) {
    let want = is_on(st) && keep_awake(st);
    let mut a = lock(&st.remote.awake);
    if let Some(t) = a.test.as_mut() {
        *t = want;
        return;
    }
    if want == a.held {
        return;
    }
    if a.thread.is_none() {
        let (tx, rx) = std::sync::mpsc::channel::<bool>();
        let spawned = std::thread::Builder::new().name("hersir-keep-awake".into()).spawn(move || {
            let mut held: Option<keepawake::KeepAwake> = None;
            while let Ok(want) = rx.recv() {
                if want && held.is_none() {
                    let made = keepawake::Builder::default()
                        .display(false)
                        .idle(true)
                        .sleep(true)
                        .reason("Your other devices use this computer's projects")
                        .app_name("Hersir")
                        .app_reverse_domain("dev.hersir.app")
                        .create();
                    match made {
                        Ok(k) => held = Some(k),
                        Err(e) => eprintln!("hersir: keeping this computer awake for Use from other devices failed: {e}"),
                    }
                } else if !want {
                    held = None;
                }
            }
        });
        if spawned.is_ok() {
            a.thread = Some(tx);
        }
    }
    if let Some(tx) = &a.thread
        && tx.send(want).is_ok()
    {
        a.held = want;
    }
}

// ---- the status ----

/// Sends `remote-changed` with the status, and sets the tray's item.
pub fn changed(st: &AppState) {
    let s = status(st);
    if let Some(set_text) = st.remote.tray.get() {
        set_text(tray_text(s.on));
    }
    (st.notify)(Note::RemoteChanged(s));
}

/// Sends `hosts-changed` with the hosts, and tells about the hosts that are back (`notify_when_back`).
pub fn hosts_changed(st: &AppState) {
    (st.notify)(Note::HostsChanged(host_list(st)));
    tell_back(st);
}

// ---- Tell me when PC is back (GA-374) ----

/// `host_notify_when_back`: a desktop notification once, when this paired host can be used again (presence shows it
/// with its switch on), or no more of it. A host that is back already is told about at once.
pub fn notify_when_back(st: &AppState, host_id: &str, on: bool) -> Result<(), String> {
    let id = host_id.trim().to_ascii_lowercase();
    if pairing::host(st, &id).is_none() {
        return Err("That computer isn't paired with this one.".into());
    }
    {
        let mut live = lock(&st.remote.live);
        if on {
            live.notify_back.insert(id);
        } else {
            live.notify_back.remove(&id);
        }
    }
    tell_back(st);
    Ok(())
}

/// The notification "PC is back", once for each host asked for that is back.
fn tell_back(st: &AppState) {
    if lock(&st.remote.live).notify_back.is_empty() {
        return;
    }
    let names: HashMap<String, String> = pairing::hosts(st).into_iter().map(|h| (h.host_id, h.name)).collect();
    let back: Vec<String> = {
        let mut live = lock(&st.remote.live);
        let asked: Vec<String> = live.notify_back.iter().cloned().collect();
        let back: Vec<String> = asked.into_iter().filter(|id| {
            let name = names.get(id).cloned().unwrap_or_default();
            matches!(host_state(&live, id, &name).0, "connected" | "connecting")
        }).collect();
        for id in &back {
            live.notify_back.remove(id);
        }
        // a host that is no longer paired isn't waited for
        live.notify_back.retain(|id| names.contains_key(id));
        back
    };
    for id in back {
        let name = names.get(&id).cloned().unwrap_or_else(|| "The other computer".into());
        (st.desktop.show)(crate::notifications::Notice {
            kind: crate::notifications::Kind::HostBack,
            title: format!("{name} is back"),
            body: format!("{name}'s projects open again in Hersir."),
            route: String::new(),
        });
    }
}

/// Every hour while the doorbell runs, and at start: the uploads older than 24 hours go (`files::sweep_uploads`).
pub(crate) fn sweep_now_and_then(st: &AppState) {
    {
        let mut swept = lock(&st.remote.swept);
        if swept.is_some_and(|t| t.elapsed() < Duration::from_secs(60 * 60)) {
            return;
        }
        *swept = Some(Instant::now());
    }
    let n = files::sweep_uploads(&st.data_dir, now());
    if n > 0 {
        eprintln!("hersir: {n} files from other devices were removed after 24 hours");
    }
}

/// The plan as Cloud Backup last saw it: whether it is active (or past due), and the line when it isn't.
fn plan_now(st: &AppState) -> (bool, Option<String>) {
    match crate::cloud::seen_plan(st) {
        Some(p) if matches!(p.status.as_str(), "active" | "past_due") && p.name != "none" => (true, None),
        Some(p) if p.status == "lapsed" => {
            let name = crate::cloud::computer_name(st);
            let ended = p.valid_until.map(crate::cloud::day_text);
            let line = match ended {
                Some(d) => format!("Hersir Cloud's plan ended on {d}: use {name} on {name} itself, or renew."),
                None => format!("Hersir Cloud's plan ended: use {name} on {name} itself, or renew."),
            };
            (false, Some(line))
        }
        Some(_) => (false, Some(NO_PLAN.into())),
        // not known yet: the server says so when it matters
        None => (true, None),
    }
}

/// What Settings → Hersir Cloud → Use from other devices shows, from what is known now.
pub fn status(st: &AppState) -> RemoteStatus {
    let on = is_on(st);
    let signed_in = crate::cloud::status(st).signed_in;
    let (plan, plan_line) = if signed_in { plan_now(st) } else { (false, None) };
    // GA-401: app.hersir.dev serves files that aren't in a signed release, while the switch is on
    let web = check_web::problem(st);
    let live = lock(&st.remote.live);
    let name = crate::cloud::computer_name(st);
    let problem = if !signed_in {
        Some(Problem { kind: "signed_out".into(), message: SIGN_IN_FIRST.into() })
    } else if let Some(line) = plan_line {
        Some(Problem { kind: "plan".into(), message: line })
    } else if web.is_some() {
        web
    } else if live.unreachable && !live.connected {
        Some(Problem {
            kind: "offline".into(),
            message: format!("Hersir Cloud can't be reached, so your devices can't reach {name} now. Hersir keeps trying."),
        })
    } else {
        None
    };
    // a device that left presence isn't connected, though its session waits a moment for it (`noise::AWAY_GRACE`)
    let devices = pairing::devices(st).into_iter().map(|d| RemoteDevice {
        connected: connected(&live, &d.device_id),
        id: d.device_id,
        name: d.name,
        kind: d.kind,
        scope: d.scope,
        last_seen_at: d.last_seen_at,
        paired_at: d.paired_at,
        push: d.push_on,
    }).collect();
    RemoteStatus {
        on, keep_awake: keep_awake(st), signed_in, plan, devices, problem, pairing: live.host_pairing.as_ref().map(|p| p.shown()),
        request: live.requests.first().map(|r| r.shown()),
    }
}

/// The hosts this computer uses, this computer first.
pub fn host_list(st: &AppState) -> Vec<Host> {
    let me = st.db.device_id().to_string();
    let mut out = vec![Host {
        id: me.clone(),
        name: crate::cloud::computer_name(st),
        state: "this".into(),
        offline_since: None,
        // HT-13: what waits for you here (waiting()); the field keeps its name, which other computers read
        inbox: crate::waiting::count(st).unwrap_or(0),
        projects: gizai_core::projects::list(&st.db).unwrap_or_default().into_iter().map(|p| HostProject {
            id: p.id,
            key: p.key,
            name: p.name,
            color: p.color,
            repo_url: p.repo_url,
        }).collect(),
        message: None,
    }];
    let live = lock(&st.remote.live);
    for h in pairing::hosts(st) {
        let (state, message) = host_state(&live, &h.host_id, &h.name);
        let projects: Vec<HostProject> = h.directory_json.as_deref().and_then(|j| serde_json::from_str::<Value>(j).ok())
            .and_then(|v| v.get("projects").cloned()).and_then(|p| serde_json::from_value(p).ok()).unwrap_or_default();
        out.push(Host {
            offline_since: if state == "offline" { live.offline_since.get(&h.host_id).copied() } else { None },
            id: h.host_id,
            name: h.name,
            state: state.into(),
            inbox: 0,
            projects,
            message,
        });
    }
    out
}

/// A host's state and its sentence, from what is known now.
pub(crate) fn host_state(live: &Live, host_id: &str, name: &str) -> (&'static str, Option<String>) {
    if let Some((why, _)) = live.marks.get(host_id) {
        match why.as_str() {
            "removed" => return ("removed", Some(removed(name))),
            "old_version" => return ("old_version", Some(old_version(name))),
            _ => {}
        }
    }
    let Some(m) = live.online.get(host_id) else { return ("offline", Some(offline(name))) };
    if live.device_sessions.get(host_id).is_some_and(|s| s.is_up()) {
        return ("connected", None);
    }
    if !m.remote_on || live.marks.get(host_id).is_some_and(|(w, _)| w == "remote_off") {
        return ("remote_off", Some(remote_off(name)));
    }
    if live.marks.get(host_id).is_some_and(|(w, _)| w == "offline") {
        return ("offline", Some(offline(name)));
    }
    ("connecting", Some(format!("Connecting to {name}…")))
}

// ---- the switch ----

/// `remote_set`: turns *Use from other devices* on or off (Hersir Cloud hears it first: `PUT /devices/me`), and
/// keep-awake. Turning it on needs a sign-in; turning it off ends every device's session (`bye` `remote_off`).
pub fn set(st: &AppState, change: RemoteChange) -> Result<RemoteStatus, String> {
    if let Some(k) = change.keep_awake {
        settings::set(&st.db, KEEP_AWAKE_KEY, &Some(k)).map_err(|e| e.to_string())?;
    }
    if let Some(on) = change.on
        && on != is_on(st)
    {
        if on {
            let s = crate::cloud::signed(st)?;
            s.api.update_device(&gizai_cloud_client::api::DeviceChanges { remote_on: Some(true), ..Default::default() })
                .map_err(|e| crate::cloud::refused(st, e))?;
            settings::set(&st.db, ON_KEY, &true).map_err(|e| e.to_string())?;
        } else {
            settings::set(&st.db, ON_KEY, &false).map_err(|e| e.to_string())?;
            noise::end_all_hosted(st, "remote_off");
            // HT-148: the phones' requests go unanswered (each ends on Hersir Cloud after its 2 minutes)
            lock(&st.remote.live).requests.clear();
            let offered = lock(&st.remote.live).host_pairing.take();
            if let Some(p) = offered {
                // its asking stops at once (GA-383)
                st.remote.moved.notify_all();
                // HT-174: one that kept a phone was confirmed, and the phone stays kept
                if !p.kept() {
                    pairing::cancel_quietly(st, &p.pairing_id);
                }
            }
            // Hersir Cloud hears it when it can; the switch is off here either way
            if let Ok(s) = crate::cloud::signed(st)
                && let Err(e) = s.api.update_device(&gizai_cloud_client::api::DeviceChanges { remote_on: Some(false), ..Default::default() })
            {
                eprintln!("hersir: telling Hersir Cloud that Use from other devices is off failed: {e}");
            }
        }
        doorbell::switched(st);
    }
    apply_awake(st);
    changed(st);
    Ok(status(st))
}

/// The tray's item: "Remote use: on · Turn off".
pub fn tray_text(on: bool) -> &'static str {
    if on { "Remote use: on · Turn off" } else { "Remote use: off · Turn on" }
}

/// The tray's item, made once with the tray (`lib.rs`'s `tray`). `Remote` keeps only a function that sets its text
/// (`TrayText`), never the item.
pub fn tray_item(app: &tauri::App, st: &AppState) -> tauri::Result<tauri::menu::MenuItem<tauri::Wry>> {
    let item = tauri::menu::MenuItem::with_id(app, "remote", tray_text(is_on(st)), true, None::<&str>)?;
    let (handle, shown) = (app.handle().clone(), item.clone());
    // handed to the main thread without waiting for it (`set_text` itself waits): at quit the main thread waits for the
    // doorbell's thread (`doorbell::stop`), which sets the text as its connection ends
    let set_text: TrayText = Box::new(move |text| {
        let shown = shown.clone();
        let _ = handle.run_on_main_thread(move || {
            let _ = shown.set_text(text);
        });
    });
    let _ = st.remote.tray.set(set_text);
    Ok(item)
}

/// The tray's item clicked: the switch the other way, off the main thread.
pub fn tray_clicked(st: &AppState) {
    let st = st.clone();
    let _ = std::thread::Builder::new().name("hersir-remote-switch".into()).spawn(move || {
        let on = !is_on(&st);
        if let Err(e) = set(&st, RemoteChange { on: Some(on), keep_awake: None }) {
            eprintln!("hersir: Use from other devices: {e}");
            changed(&st);
        }
    });
}

/// At start (`lib.rs`'s setup): keep-awake as the switch says, and the doorbell.
pub fn start(st: &AppState) {
    apply_awake(st);
    doorbell::start(st);
}

/// At quit, and in tests: every session ends (`bye` `quit` to its devices, `bye` to its hosts), the pairing this host
/// offers is let go here, so its asking stops (GA-383; Hersir Cloud ends it after its 5 minutes), and the doorbell stops.
pub fn stop(st: &AppState) {
    lock(&st.remote.live).requests.clear();
    if lock(&st.remote.live).host_pairing.take().is_some() {
        st.remote.moved.notify_all();
    }
    let had = !lock(&st.remote.live).host_sessions.is_empty();
    noise::end_all_hosted(st, "quit");
    let had = noise::bye_to_hosts(st) || had;
    // the doorbell sends the byes on its next round
    if had {
        std::thread::sleep(Duration::from_millis(400));
    }
    doorbell::stop(st);
    let mut a = lock(&st.remote.awake);
    if let Some(tx) = a.thread.take() {
        let _ = tx.send(false);
    }
    a.held = false;
}

/// Waits on `moved` until `done` says so, at most `limit`.
pub(crate) fn wait_until(st: &AppState, limit: Duration, mut done: impl FnMut(&mut Live) -> bool) -> bool {
    let until = std::time::Instant::now() + limit;
    let mut live = lock(&st.remote.live);
    loop {
        if done(&mut live) {
            return true;
        }
        let now = std::time::Instant::now();
        if now >= until {
            return false;
        }
        live = st.remote.moved.wait_timeout(live, until - now).map(|(g, _)| g).unwrap_or_else(|p| p.into_inner().0);
    }
}

/// Now, in ms.
pub(crate) fn now() -> i64 {
    ids::now_ms()
}

/// A version's numbers ("0.21.0" → [0, 21, 0]), to compare.
pub(crate) fn version(v: &str) -> Vec<u64> {
    v.trim().trim_start_matches(|c: char| !c.is_ascii_digit()).split(['.', '-', '+']).take(3).map(|p| p.parse().unwrap_or(0)).collect()
}

/// An app string's version: "hersir-desktop 0.21.0" → "0.21.0".
pub(crate) fn app_version(app: &str) -> &str {
    app.rsplit(' ').next().unwrap_or_default()
}

// ---- the commands (research 5.8) ----

type R<T> = Result<T, String>;

async fn off<T: Send + 'static>(st: &AppState, f: impl FnOnce(&AppState) -> R<T> + Send + 'static) -> R<T> {
    let st = st.clone();
    tauri::async_runtime::spawn_blocking(move || f(&st)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn remote_status(st: tauri::State<'_, AppState>) -> R<RemoteStatus> {
    off(&st, |st| Ok(status(st))).await
}

/// `remote_set`: the window sends `invoke("remote_set", { s: { on?, keepAwake? } })` (research 5.8's `remoteSet(s)`).
#[tauri::command]
pub async fn remote_set(st: tauri::State<'_, AppState>, s: RemoteChange) -> R<RemoteStatus> {
    off(&st, move |st| set(st, s)).await
}

#[tauri::command]
pub async fn remote_pair_start(st: tauri::State<'_, AppState>) -> R<Pairing> {
    off(&st, pairing::start).await
}

/// HT-174: a new slot in place of the pairing the window shows, shortly before it runs out (its `renewAt`), while nobody
/// joined it; else that pairing as it is now (HOST_ONLY).
#[tauri::command]
pub async fn remote_pair_renew(st: tauri::State<'_, AppState>, pairing_id: String) -> R<Pairing> {
    off(&st, move |st| pairing::renew(st, &pairing_id)).await
}

#[tauri::command]
pub async fn remote_pair_answer(st: tauri::State<'_, AppState>, pairing_id: String, add: bool, scope: String) -> R<RemoteStatus> {
    off(&st, move |st| pairing::answer(st, &pairing_id, add, &scope)).await
}

/// HT-148: Add (`add` true) or Not this phone on a signed-in phone's request ("Add iPhone to PC?").
#[tauri::command]
pub async fn remote_pair_request_answer(st: tauri::State<'_, AppState>, id: String, add: bool) -> R<RemoteStatus> {
    off(&st, move |st| pairing::answer_request(st, &id, add)).await
}

#[tauri::command]
pub async fn remote_pair_cancel(st: tauri::State<'_, AppState>, pairing_id: String) -> R<()> {
    off(&st, move |st| pairing::cancel(st, &pairing_id)).await
}

#[tauri::command]
pub async fn remote_remove_device(st: tauri::State<'_, AppState>, id: String) -> R<RemoteStatus> {
    off(&st, move |st| pairing::remove_device(st, &id)).await
}

/// `remote_device_log`: what a device did on this host in the last 30 days (`remote_log`), newest first, at most 50.
#[tauri::command]
pub async fn remote_device_log(st: tauri::State<'_, AppState>, id: String) -> R<Vec<dispatch::RemoteAction>> {
    off(&st, move |st| dispatch::device_log(st, &id)).await
}

#[tauri::command]
pub async fn remote_disconnect_all(st: tauri::State<'_, AppState>) -> R<()> {
    off(&st, |st| {
        noise::end_all_hosted(st, "quit");
        changed(st);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn hosts(st: tauri::State<'_, AppState>) -> R<Vec<Host>> {
    off(&st, |st| Ok(host_list(st))).await
}

/// `host_pair`: the `HP-` code a host shows; `host_id` (beyond 5.8's contract, optional) is the computer *Add a
/// computer* paired with, for its name in a refusal before the host is known.
#[tauri::command]
pub async fn host_pair(st: tauri::State<'_, AppState>, code: String, host_id: Option<String>) -> R<Vec<Host>> {
    off(&st, move |st| pairing::pair(st, &code, host_id.as_deref())).await
}

#[tauri::command]
pub async fn host_check_again(st: tauri::State<'_, AppState>, host_id: String) -> R<Host> {
    off(&st, move |st| noise::check_again(st, &host_id)).await
}

/// `host_notify_when_back`: *Tell me when PC is back* on a host's offline page (research 3.11, A2).
#[tauri::command]
pub async fn host_notify_when_back(st: tauri::State<'_, AppState>, host_id: String, on: bool) -> R<()> {
    off(&st, move |st| notify_when_back(st, &host_id, on)).await
}
