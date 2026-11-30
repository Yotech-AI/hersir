# Hersir on your other computers: the connection, pairing, the session, and what a device may do

A project lives on its **host**, the computer that made it. Another computer's Hersir (a **device**) pairs with that host
and sends the host's own commands through Hersir Cloud, end to end encrypted; the host runs them as if they were clicked
there. Nothing is copied to the device. The server's side is Hersir Cloud's `PROTOCOL.md`, *The relay*; the plan is
`docs/research/hersir-cloud-personal.md`, 3.11 to 3.13, 3.15 and 5.8. This page is what the server leaves to the apps,
as GA-325 and GA-373 built it: what the PWA (the web client) has to do the same way.

| Part | Where |
|---|---|
| The relay's calls, the `HP-` code and the MACs, the Noise session and its frames, the Pusher-protocol client | `crates/gizai-cloud-client/src/{relay,pairing,noise,pusher}.rs` |
| The fake Hersir Cloud's relay and Reverb | `crates/gizai-cloud-client/src/fake_relay.rs` |
| The switch, keep-awake, the tray, the commands and events | `src-tauri/src/remote/mod.rs` |
| The connection to Reverb (the doorbell) | `src-tauri/src/remote/doorbell.rs` |
| Pairing, `remote_devices` and `remote_hosts` | `src-tauri/src/remote/pairing.rs` |
| The sessions, calls and what ends them | `src-tauri/src/remote/noise.rs` |
| What a host runs for a device: the allowlist, the two forms' fields, `remote_log` | `src-tauri/src/remote/dispatch.rs` |
| The host's events in the session: `watch`, the 250 ms batches | `src-tauri/src/remote/events.rs` |
| The desktop as a device: the window's commands for another host, `host_select` | `src-tauri/src/remote/forward.rs` |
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
  whether it was done.".
- **Removing a device** on its host removes their pair (`DELETE /pairs/{host}/{device}`): its session ends with `bye`
  `removed`, and the device shows "This device was removed from PC.".

## What a device may do (GA-373)

A device's `call` names one of the host's own commands with its arguments as the window's `invoke` sends them
(camelCase). The host checks the command against its allowlist and the device's scope **before it reads the arguments**,
then runs it with the same function as its own window, so every rule of the command holds (an approval runs once). The
allowlist is research 3.12's groups *as they are* and *need a change*, plus `project_time`, the Docs page's
`docs_index`, `docs_source` and `docs_commit`, and `cloud_status` (read-only on a device's Settings): the
`remote_commands!` list in `dispatch.rs`. Every other command is on its `HOST_ONLY`. An answer is `ok`, or `err` with a
sentence and a kind:

| Kind | When | Sentence (PC is the host's name, MacBook the device's) |
|---|---|---|
| `unknown` | a command this host doesn't know | Update Hersir on PC to do this from here. |
| `host_only` | a command on `HOST_ONLY` (the terminal, the editor, folders, what widens what agents may run, accounts, the updater, backups, Hersir Cloud's sign-in, Use from other devices, the app and its window) | This can only be done on PC itself. |
| `host_only` | `save_project` changing the folder (`repoPath`), `worktreeCopy`, `worktreeInstall`, `worktreeSetup` or `previewCommand` (a new project: setting one) | The project's folder and setup commands can only be changed on PC. |
| `host_only` | `save_project` changing `leadMayMerge` (a new project: turning it on) | Whether the Chief may merge can only be changed on PC. |
| `host_only` | `save_settings` changing `claudeBin` or `ghBin` | The programs Hersir starts can only be changed on PC. |
| `host_only` | … `dataDir` | The data folder can only be changed on PC. |
| `host_only` | … `editorRoots` | The Editor's folders can only be changed on PC. |
| `host_only` | … `pushOver` | How pushes reach GitHub can only be changed on PC. |
| `host_only` | … `previewPortFrom` or `previewPortTo` | The preview ports can only be changed on PC. |
| `host_only` | … `runsMemoryGb`, `runsMemoryPerRunGb` or `runsCpuCores` | Memory and CPU for agent runs can only be changed on PC. |
| `refused` | *Board and chat only*: `start_run`, `stop_run`, `continue_run`, `continue_after_run_for_me`, `approve_pending_action(s)`, `discard_pending_action` | PC lets MacBook use its board and chat only: no Run, Stop, Continue or approvals. |
| `refused` | file paths in `add_files`, `check_files` and `send_chat`'s `files`, and `paste_clipboard_image` (the host's own clipboard) | Files from another device must be uploaded. |
| `refused` | `open_file`, `screenshot_bytes` (GA-374 answers them with a blob) | Files on PC can't be opened on another device yet. |
| `failed` | the command's own error; an answer over 1 MiB (GA-374 sends those as a blob) | the command's own sentence; PC's answer is too large to send to this device. |

A field of the two forms counts as changed when it differs from what the host has now; one left out keeps it, as the
commands do. Each write a device made (the command, and the card's identifier, the chat's title or the project's key) goes
in `remote_log` for 30 days; `remote_device_log(id)` gives the device's last 50, newest first.

## The host's events

A device sends `{ "t": "watch", "events": [...] }` to the host its window shows, with the eight events of research 5.8
(`rows-changed`, `runs-changed`, `run-events`, `chat-changed`, `chat-events`, `backups-changed`, `restore-changed`,
`update-changed`), and `{ "t": "watch", "events": [] }` to a host it no longer shows; a new session watches nothing until
the device says so. The host sends `{ "t": "event", "name", "payload" }` with the payload its own window gets.
`run-events` and `chat-events` go at most once every 250 ms per device and per run or chat, with every event since the
one before, in order; the others go at once (the same one twice in a round, once). A device emits them to its window under
their own names (`Note::Forwarded`) only while the window shows that host, and meanwhile keeps its own eight events out of
the window. Another computer's events never go on to this computer's own devices.

## The desktop as a device

The app's `invoke_handler` is `forward::handler` around `generate_handler!`'s: while the window shows another host
(`host_select(hostId)`; this computer's own id goes back to its own workspace), each command but the window's own goes to
that host with its payload (`noise::call`, at most 10 minutes), and the host's answer or sentence settles the window's
`invoke`. The window's own commands are those of `WINDOW_OWN` in `src/api.ts`: `app_info`, `exit_app`, `selftest_*`,
`tour_*`, `set_unsaved_edits`, `close_answer`, `glass_support`, the onboarding's, `dismiss_unexpected_end`,
`remote_*`, `hosts`, `host_*`, `repo_elsewhere`, `cloud_computers` and `cloud_open_account`. `tauri::ipc::Invoke`
isn't stable across Tauri's minor versions, so Tauri is pinned to 2.12 (`~2.12`).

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
`test_state` sets) keeps the system's keep-awake out of it, and `set_battery` picks the default. A host runs its devices'
calls once a test gives it a handler, `remote.set_handler(remote::dispatch::handler(runner))`: with
`dispatch::tauri_runner` over a mock app (`tauri::test::mock_builder()`, Tauri's `test` feature) that manages the host's
`AppState`, the device's calls run the same commands as the window's (the allowlisted ones take any runtime); or with a
runner of the test's own. A test that sets its own `notify` wraps it in `remote::events::tap`, so the host's devices still
hear its events, and a device shows a host with `remote::forward::select`. The fake can change a
byte of, replay, swap or drop the next `client-m` (`tamper_next`), close a device's connections (`disconnect`), end a
pairing's 5 minutes (`expire_pairing`), and put another key in the next join or confirmation
(`replace_next_join_key`, `replace_next_confirm_key`). Noise's own test vectors for `Noise_KK_25519_AESGCM_SHA256`
(cacophony's) run against `gizai_cloud_client::noise::snow` with `noise::params()`.
