# Hersir on your other computers: the connection, pairing and the session

A project lives on its **host**, the computer that made it. Another computer's Hersir (a **device**) pairs with that host
and sends the host's own commands through Hersir Cloud, end to end encrypted; the host runs them as if they were clicked
there. Nothing is copied to the device. The server's side is Hersir Cloud's `PROTOCOL.md`, *The relay*; the plan is
`docs/research/hersir-cloud-personal.md`, 3.11 to 3.13, 3.15 and 5.8. This page is what the server leaves to the apps,
as GA-325 built it: what the PWA (the web client) has to do the same way.

| Part | Where |
|---|---|
| The relay's calls, the `HP-` code and the MACs, the Noise session and its frames, the Pusher-protocol client | `crates/gizai-cloud-client/src/{relay,pairing,noise,pusher}.rs` |
| The fake Hersir Cloud's relay and Reverb | `crates/gizai-cloud-client/src/fake_relay.rs` |
| The switch, keep-awake, the tray, the commands and events | `src-tauri/src/remote/mod.rs` |
| The connection to Reverb (the doorbell) | `src-tauri/src/remote/doorbell.rs` |
| Pairing, `remote_devices` and `remote_hosts` | `src-tauri/src/remote/pairing.rs` |
| The sessions, calls and what ends them | `src-tauri/src/remote/noise.rs` |
| The tables (schema 26) | `crates/gizai-core/migrations/0026_remote.sql` |

## The switch

*Use from other devices* is a this-computer setting, `remote_on`, off by default. Turning it on needs a Hersir Cloud
sign-in and tells the server (`PUT /devices/me { remote_on: true }`, again after each sign-in, which sets it off there).
Only while it is on does a host join its devices' channels and answer their sessions. Off: each session ends with
`{ "t": "bye", "why": "remote_off" }`. The tray menu has the switch too: *Remote use: on · Turn off*.

While it is on, Hersir asks the system to keep the computer awake (not its screen): systemd-inhibit's idle and sleep
locks over D-Bus on Linux, an IOKit assertion on macOS, `SetThreadExecutionState` on Windows (the `keepawake` crate).
`remote_keep_awake` turns that off; without it, it is on for a computer without a battery and off on a laptop.

## The code

A host shows `HP-` and 40 characters in ten groups of four, of the recovery code's alphabet
(`0123456789ABCDEFGHJKMNPQRSTVWXYZ`; typed O counts as 0, I and L as 1):

- the first 39 characters hold 195 bits, 5 to a character, the first bit first: the pairing id's 16 bytes (the UUID's
  bytes), the pairing secret's 8 bytes, and 3 bits that hint at the host (the 3 lowest bits of the first byte of
  SHA-256 of the host's device id in lowercase), so a device can name the host in a sentence before it knows it;
- the last is the check character: Luhn mod 32 over the 39 values, as the recovery code's.

The whole pairing id is in it, since the server has no short form to look one up by; that is why the code is 40
characters, not research 3.13's 26. The QR code holds `https://app.hersir.dev/pair#p=<pairing id>&h=<host id>&s=<secret
in base64url without padding>`. A pairing works for 5 minutes and can be joined once.

## The MACs

The key is `HKDF-SHA256(salt = "hersir-pair-1", ikm = the secret, info = the pairing id in lowercase)`, 32 bytes. Each MAC
is HMAC-SHA256 under it over a list of fields, each as its length (2 bytes, big-endian) and its bytes; ids are in
lowercase, keys are their raw 32 bytes.

- The device's (`POST /pairings/{id}/join`): `"device"`, the pairing id, the device's id, name and kind, its X25519 key,
  its Ed25519 key.
- The host's (`POST /pairings/{id}/confirm`): `"host"`, the pairing id, the host's id, the device's id, the host's
  X25519 and Ed25519 keys, the device's X25519 and Ed25519 keys, and one byte: 1 when it pairs both ways, else 0.

A host checks the device's MAC before it asks *Add MacBook to PC?*; one that doesn't match ends the pairing. A device
checks the host's MAC with both ways and without, which tells it whether the host is its device too; one that matches
neither removes the pairs the server made. Two desktops always pair both ways; the host's choice of what the device may
do (`full` or `board`) is for the device, and the other direction is `full`.

## The session

`Noise_KK_25519_AESGCM_SHA256` (`snow`), the prologue `"hersir-remote/1" ‖ host id ‖ device id` (ids in lowercase), the
device starting; each side's static key is its X25519 key pinned at pairing. The payloads are PROTOCOL.md's: the
device's `{ "v": 1, "app": "hersir-desktop 0.21.0", "scope_seen": … }`, the host's `{ "v": 1, "app": …, "name": …,
"scope": …, "min_device": "0.21.0" }`. A device whose version is below `min_device`, or a host below the device's own
minimum (0.21.0), shows the host as *PC runs an older Hersir*.

**Messages** are JSON (at most 1 MiB) with one byte in front: 0 as it is, 1 deflated (raw DEFLATE, for JSON over 1 KiB).
That text is cut into parts of at most 49,136 bytes; each part is one Noise transport message (at most 49,152 bytes with
its tag), sent as one `client-m` frame `{ "s", "n", "p", "of", "d" }`:

- `s`: the session's id, 32 lowercase hex characters, made by the device; its first frame starts a session;
- `n`: the sender's frame counter in this session, from 0 (the handshake's message is 0), one more for every frame;
- `p` and `of`: this part, from 0, and the message's number of parts;
- `d`: the Noise message in standard base64.

A frame whose `n` isn't the next one (a replay, a frame left out, two swapped), whose part isn't the next one, or that
doesn't open (a changed byte) ends the session; so does a session's first frame coming again. A host that ends a
session that way says `{ "t": "bye", "why": "quit" }` on its sending side, so the device starts a new session on its
next call. A session lasts at most 12 hours. The blob key of PROTOCOL.md is `HKDF-SHA256(ikm = the handshake hash,
info = "hersir-blob" ‖ blob id)` (`Session::blob_key`; GA-374).

## Who connects, and when

- **The doorbell**: one connection to Reverb while the computer is signed in, on `private-account.<user>` and
  `presence-account.<user>`. A host joins its devices' `private-remote.<host>.<device>` channels before presence, so a
  device that sees it come finds it listening. A dropped connection is made again, 2 seconds up to a minute apart.
- **A device** starts a session when a paired host is online with its switch on (presence), after pairing, on *Check
  again* and on a call; a handshake without an answer in 10 seconds shows the host offline. After a `bye` it waits a
  minute before it starts one by itself; a call starts one at once.
- **A device that leaves presence** ends its sessions on its hosts only when it isn't back within 30 seconds (then with
  `bye` `quit`, should it be there after all); one that quits says `{ "t": "bye" }` to its hosts first. A computer
  leaves presence and joins it again when its own switch changes, since presence carries `remote_on` as it was when it
  joined: as a device it goes on with its sessions meanwhile. A host that leaves presence ends its devices' sessions at
  once.
- **A quiet session** (20 seconds without a frame from the host) asks the host `{ "t": "call", "cmd": "remote_ping" }`,
  which a host answers at once with `ok` (an older one with its `err`); no answer in 15 seconds and the host shows offline.
  So a host that loses its power or network shows offline within a minute, before Reverb drops it from presence.
- **A call** (`remote::noise::call`, for GA-373's forwarding) to a host that is offline is refused at once with "PC is
  offline.", and nothing is queued; one to a host that removed the device, has its switch off or runs an older Hersir
  gets that sentence. One on its way when the host goes fails with "PC went offline before it answered. Check on PC
  whether it was done.". Until GA-373 a host answers every call with "Update Hersir on PC to do this from here.".
- **Removing a device** on its host removes their pair (`DELETE /pairs/{host}/{device}`): its session ends with `bye`
  `removed`, and the device shows "This device was removed from PC.".

## Two Hersirs on one computer

Each needs its own data folder and keychain, and a debug build:

```sh
cargo run -p gizai-cloud-client --example fake-cloud 8787   # prints HERSIR_CLOUD_URL and HERSIR_CLOUD_ENTITLEMENT_KEY
HERSIR_DATA_DIR=/tmp/pc  HERSIR_FAKE_KEYCHAIN=/tmp/pc.keychain  HERSIR_CLOUD_URL=http://127.0.0.1:8787 \
  HERSIR_CLOUD_ENTITLEMENT_KEY=<printed> npm run tauri dev
HERSIR_DATA_DIR=/tmp/mac HERSIR_FAKE_KEYCHAIN=/tmp/mac.keychain HERSIR_CLOUD_URL=http://127.0.0.1:8787 \
  HERSIR_CLOUD_ENTITLEMENT_KEY=<printed> npm run tauri dev
```

The fake's Reverb is on its own port (`ws://127.0.0.1:8787/app/<key>`). Against Hersir Cloud run locally (`php artisan
serve`, `php artisan reverb:start`), a debug build also reads `HERSIR_CLOUD_REVERB_URL` (such as `http://127.0.0.1:8080`)
and `HERSIR_CLOUD_REVERB_KEY` (its `REVERB_APP_KEY`). Tests do the same in one program: `test_state` for each Hersir,
`cloud::Cloud::set_config` at the fake, a sign-in, then `remote::start`; `remote::Remote::hold_for_tests` (which
`test_state` sets) keeps the system's keep-awake out of it, and `set_battery` picks the default. The fake can change a
byte of, replay, swap or drop the next `client-m` (`tamper_next`), close a device's connections (`disconnect`), end a
pairing's 5 minutes (`expire_pairing`), and put another key in the next join or confirmation
(`replace_next_join_key`, `replace_next_confirm_key`). Noise's own test vectors for `Noise_KK_25519_AESGCM_SHA256`
(cacophony's) run against `gizai_cloud_client::noise::snow` with `noise::params()`.
