# Hersir on your other computers: the connection, pairing, the session, what a device may do, and files

A project lives on its **host**, the computer that made it. Another computer's Hersir (a **device**) pairs with that host
and sends the host's own commands through Hersir Cloud, end to end encrypted; the host runs them as if they were clicked
there. Nothing is copied to the device. The server's side is Hersir Cloud's `PROTOCOL.md`, *The relay*; the plan is
`docs/research/hersir-cloud-personal.md`, 3.11 to 3.13, 3.15 and 5.8. This page is what the server leaves to the apps,
as GA-325, GA-373 and GA-374 built it and GA-380 made it safer (GA-375's security check): what the PWA (the web client)
has to do the same way. PROTOCOL.md still describes the frame and the blob key from before GA-380; the server only
relays them, and this page has them as they are now.

| Part | Where |
|---|---|
| The relay's calls, the `HP-` code and the MACs, the Noise session and its frames, the Pusher-protocol client | `crates/gizai-cloud-client/src/{relay,pairing,noise,pusher}.rs` |
| A blob: its sealing, upload and download | `crates/gizai-cloud-client/src/blob.rs` |
| The fake Hersir Cloud's relay, its blobs and Reverb | `crates/gizai-cloud-client/src/fake_relay.rs` |
| The switch, keep-awake, the tray, the commands and events | `src-tauri/src/remote/mod.rs` |
| The connection to Reverb (the doorbell) | `src-tauri/src/remote/doorbell.rs` |
| Pairing, `remote_devices` and `remote_hosts`; a signed-in phone's request (HT-148) | `src-tauri/src/remote/pairing.rs` |
| The computer's question about a phone's request: *Add iPhone to PC?* with the two numbers (HT-148) | `src/components/PairRequest.tsx` |
| *Connect a phone*: the QR code that renews itself, the `HP-` line, *Phone connected* (HT-174) | `src/components/PairDialog.tsx` |
| The phone's pairing: P1 to P6, the two numbers, the QR link (HT-148) | `src/web/pair.ts`, `src/web/pairing.ts`, `src/web/screens.tsx`, `src/web/main.ts` |
| The sessions, calls and what ends them | `src-tauri/src/remote/noise.rs` |
| What a host runs for a device: the allowlist, the two forms' fields, `remote_log` | `src-tauri/src/remote/dispatch.rs` |
| The host's events in the session: `watch`, the 250 ms batches | `src-tauri/src/remote/events.rs` |
| The desktop as a device: the window's commands for another host, `host_select` | `src-tauri/src/remote/forward.rs` |
| Files in and out: uploads, `remote:` paths, blob answers | `src-tauri/src/remote/files.rs` |
| The host's directory, `repo_elsewhere` | `src-tauri/src/remote/directory.rs` |
| Pushes to the phone: who gets one, `remote_push_set` (GA-399), `remote_push_kinds` (HT-154) | `src-tauri/src/remote/push.rs`, `src-tauri/src/notifications.rs` |
| A push's key, its sealed body and `POST /push`; the test vector | `crates/gizai-cloud-client/src/push.rs`, `crates/gizai-cloud-client/tests/push-vector.json` |
| The phone's side of pushes: the service worker, Allow notifications, installing (GA-400) | `src/web/sw.ts`, `src/web/push.ts`, `src/web/notify.ts`, `src/web/WebSettings.tsx`, `public/` |
| The tables (schema 26) | `crates/gizai-core/migrations/0026_remote.sql` |

## The switch

*Use from other devices* is a this-computer setting, `remote_on`, off by default. Turning it on needs a Hersir Cloud
sign-in and tells the server (`PUT /devices/me { remote_on: true }`, again after each sign-in, which sets it off there).
Only while it is on does a host join its devices' channels and answer their sessions. Off: each session ends with
`{ "t": "bye", "why": "remote_off" }`. The tray menu has the switch too: *Remote use: on · Turn off*.

While it is on, Hersir asks the system to keep the computer awake (not its screen): systemd-inhibit's idle and sleep
locks over D-Bus on Linux, an IOKit assertion on macOS, `SetThreadExecutionState` on Windows (the `keepawake` crate).
`remote_keep_awake` turns that off; without it, it is on for a computer without a battery and off on a laptop.

## Connect a phone: a QR code that renews itself (HT-174)

Settings → Hersir Cloud → Use from other devices → **Connect a phone** (*Add a device* before HT-174,
`src/components/PairDialog.tsx`) is how a phone pairs by scanning, and how another computer pairs by typing the code:

1. The host asks Hersir Cloud for a slot (`remote_pair_start`: `POST /pairings`, 5 minutes), and the dialog shows its QR
   code, *Open app.hersir.dev on your phone and tap Connect a computer, or scan this with your phone's camera.* and, as
   a smaller line, *Another computer? Type this code there: HP-…*.
2. **The slot renews itself.** The pairing carries `renewAt`: 30 seconds before its `expiresAt`, or a quarter of what
   was left of a shorter slot, and never sooner than a second after it was made (`pairing::renew_at`). Then the dialog
   asks for a new one (`remote_pair_renew`, on `HOST_ONLY`). While nobody joined the pairing (its time over counts as
   nobody), the new slot takes its place and the old one is cancelled (`DELETE /pairings/{id}`), as *Show a new code*
   does; the window never shows *This code has expired.* while it is open. A device that joined it before or while the
   new slot was asked for keeps it: the answer is that pairing as it is, and the new slot is cancelled again. A pairing
   no longer offered is `That pairing has ended: show a new code.`. A slot that couldn't be had is asked for again 5
   seconds later, and only when the one on screen ran out meanwhile does the dialog say why, with *Show a new code*.
   Closing the dialog cancels the slot, as before.
3. **A phone of the account is kept at once.** A device that joins with `kind: "web"` and a MAC that matches the secret
   was in front of this computer (the secret is only on its screen), and Hersir Cloud lets only a device of the same
   account join (`PairingController::find`: `403 not_yours` otherwise; an expired or used pairing is `404`). So the host
   confirms the pairing (`POST /pairings/{id}/confirm`, `both_ways: false`) and keeps the phone in `remote_devices`
   (`full`) with no *Add*, as *Add* would (`pairing::keep_phone`). The status's pairing has `connected: true` and the
   phone in `joined`, and the dialog shows **Phone connected**, *iPhone can now use PC.*, and closes by itself after 3
   seconds. Closing it only lets the pairing go here (`remote_pair_cancel`): one that kept a phone is never cancelled on
   Hersir Cloud. When Hersir Cloud no longer has the pairing, it ended (`That pairing has ended: show a new code.`); any
   other refusal of the confirmation leaves the question *Add iPhone to PC?*, whose *Add* tries again.
4. A MAC that doesn't match ends the pairing, as before. **A desktop** that joins with the typed `HP-` code still gets
   *Add MacBook to PC?* (`remote_pair_answer`), and the two pair both ways.

A signed-in phone that picks this computer from its list (HT-148, below) is still asked about with the two numbers: that
stays, as the phone's fallback.

## A signed-in phone: pick a computer, check two numbers (HT-148)

A phone signed in to the account pairs without a code (`design/pwa-2/README.md`, *Sign-in and pairing, as one flow*):

1. **P1, Pick a computer** (`src/web/pair.ts`, `computers`): the account's computers from `GET /devices` (kind
   `desktop`, not removed, not this phone, not paired with it yet), online first, each with *On*, *Asleep since 08:12*
   or *Use from other devices is off*. With one, P1 is skipped. Under the list: *Not listed? Open Hersir on it and sign
   in with you@example.com.*
2. **P2, Add this phone on PC** (`askComputer`): the phone sends `POST /pairings/requests` with its two public keys,
   shows the two numbers (below) and *Waiting for PC · 1:52 left*, and waits for the answer: `pairing.answered` on the
   account's channel, and `GET /pairs` every 3 seconds for a new pair (the event is a hint, as in GA-383). A computer
   that is online with its switch off isn't asked: P6 says so.
3. **The computer** hears `pairing.requested` (`remote::pairing::requested`). Only while *Use from other devices* is on,
   it reads the request (`GET /pairings/requests/{id}`), works out the two numbers from its own keys and the phone's,
   and the window asks by itself over any page (`PairRequests` in `App.tsx`, the status's `request` in
   `remote-changed`): **Add iPhone to PC?** with the two numbers, *Add* and **Not this phone**
   (`remote_pair_request_answer`, on `HOST_ONLY`). With the window out of sight, a desktop notification says so. Escape
   or a click outside is *Not this phone*. A request goes after its 2 minutes (`tick`); at most 4 wait at once, the
   oldest first.
4. **Add** answers `POST /pairings/requests/{id}/answer { accept: true }`, then keeps the phone in `remote_devices`
   (kind `web`, `full`, its keys from the request) and joins its channel, as Add on a device that joined a pairing does.
   The phone keeps the computer with the keys from `GET /devices` its numbers came from: **P3, PC added this phone**,
   *Open the chat*.
5. **Not this phone** answers `{ accept: false }`: **P4**, *PC didn't add this phone. Someone clicked Not this phone on
   PC. Nothing was paired.* No answer within the 2 minutes: **P5**, *PC didn't answer. Nobody clicked Add on PC within 2
   minutes. Nothing was paired.* A computer that isn't online (`409 offline`): **P6**, *PC isn't answering. PC is asleep,
   or Hersir is closed there. Wake it and open Hersir, then ask again.* with *Last seen at 08:12*. Each has *Ask PC
   again*, and *Pick another computer* when there is another.

The phone's name isn't asked: it is made from the browser (`deviceName`, as at sign-in) and changed in Devices. *Add to
Home Screen* no longer comes between pairing and the chat.

**The two numbers** (`gizai_cloud_client::pairing::pairing_numbers`, `src/web/pairing.ts` `pairingNumbers`): both sides
work them out from the four public keys of the pair it makes, each its raw 32 bytes:

```
h = SHA-256("hersir-pair-numbers-1" ‖ computer's X25519 key ‖ computer's Ed25519 key ‖ phone's X25519 key ‖ phone's Ed25519 key)
n = (h's first 4 bytes as a big-endian number) mod 1,000,000
the first number = n div 1,000, the second = n mod 1,000, each written with three digits ("047")
```

The phone takes the computer's keys from `GET /devices`, the computer the phone's from the request. A look-alike request
(another device's, or one with a key put in between) shows other numbers, but for one chance in a million, so the person
who checks them adds only this phone. What the numbers don't guard against: Hersir Cloud itself, which passes on both
keys before the numbers show, could search about a million keys for a look-alike with the same numbers. The QR link's
secret, which Hersir Cloud never sees, does guard against that.

**PROTOCOL.md's section** (Hersir Cloud's card builds the same, word for word), `https://cloud.hersir.dev/api/v1`, errors
as `{ error, message }`:

| Call | Who | Body → answer | Errors |
|---|---|---|---|
| `GET /devices` (exists) | the phone | the account's devices; a computer has kind `desktop`, with `name`, `online`, `remote_on`, `last_seen_at`, `box_pub` and `sign_pub` | |
| `POST /pairings/requests` | the phone's token | `{ host_device_id, phone_x25519_pub, phone_ed25519_pub }` (keys in base64 of 32 bytes) → `201 { id, expires_at }`, 2 minutes | `404 no_such_device` (not one of the account's computers), `409 offline` (not online), `402 plan_required`, `422 invalid` |
| `GET /pairings/requests/{id}` | the computer asked | → `{ id, phone_device_id, phone_name, phone_x25519_pub, phone_ed25519_pub, expires_at }` | `410 expired` after `expires_at`; `404 not_found` for another computer's request or one answered |
| `POST /pairings/requests/{id}/answer` | the computer asked | `{ accept: true \| false }` → `200 {}`; `accept` true makes the pair (computer, phone) as `POST /pairings/{id}/confirm` does | `410 expired`, `404 not_found`, `422 invalid` |

Reverb, on `private-account.<user>`: `pairing.requested { id, phone_device_id, phone_name }` to the chosen computer's
connections only, and `pairing.answered { id, accepted }` to the phone's connections only. After `expires_at` the request
is gone.

## The code

The QR link and the code are how a phone pairs by scanning *Connect a phone* (HT-174, above; a signed-in phone may pick
the computer from its list instead, HT-148), and how two computers pair. The PWA has no field to type the code.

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

A host checks the device's MAC before it asks *Add MacBook to PC?*, or before it keeps a phone at once (HT-174); one that
doesn't match ends the pairing. A device
checks the host's MAC with both ways and without, which tells it whether the host is its device too; one that matches
neither removes the pairs the server made. Two desktops always pair both ways, each `full` (GA-381: the host no longer
offers *Board and chat only*, so a new device is `full`; `board` stays in `dispatch.rs` for the phone app).

## The session

`Noise_KK_25519_AESGCM_SHA256` (`snow`), the prologue `"hersir-remote/1" ‖ host id ‖ device id` (ids in lowercase), the
device starting; each side's static key is its X25519 key pinned at pairing. The payloads are PROTOCOL.md's: the
device's `{ "v": 1, "app": "hersir-desktop 0.22.0", "scope_seen": … }`, the host's `{ "v": 1, "app": …, "name": …,
"scope": …, "min_device": "0.22.0" }`. A device whose version is below `min_device`, or a host below the device's own
minimum (`MIN_VERSION`, 0.22.0 since GA-386: the first with GA-380's frames and blob keys, which an older Hersir passed
0.21.0's check with and then couldn't read), shows the host as *Update Hersir on PC to use it from here.* A host keeps no
session for a device below its minimum: the device reads `min_device` in the answer and says so itself.

**Messages** are JSON (at most 1 MiB) with one byte in front: 0 as it is, 1 deflated (raw DEFLATE, for JSON over 1 KiB).
A deflated message is one whole DEFLATE stream that ends exactly where the message's text ends. That text is cut into
parts of at most 49,128 bytes. Each part is one Noise transport message (at most 49,152 bytes with its tag) whose
plaintext is the part's place and then its bytes (GA-380):

```
p (4 bytes, big-endian) ‖ of (4 bytes, big-endian) ‖ the part's bytes (at most 49,128)
```

Each is sent as one `client-m` frame `{ "s", "n", "p", "of", "d" }`:

- `s`: the session's id, 32 lowercase hex characters, made by the device; its first frame starts a session;
- `n`: the sender's frame counter in this session, from 0 (the handshake's message is 0), one more for every frame;
- `p` and `of`: this part, from 0, and the message's number of parts, the same as the 8 bytes sealed in `d`;
- `d`: the Noise message in standard base64.

The handshake's two frames (`n` 0) are Noise handshake messages over the payloads' JSON, without the 8 bytes; they are
always `p` 0 of 1.

A frame whose `n` isn't the next one (a replay, a frame left out, two swapped), whose part isn't the next one, that
doesn't open (a changed byte) or whose `p` or `of` isn't the one sealed in it ends the session; so does a deflated
message with bytes after its DEFLATE stream or a stream cut short, and a session's first frame coming again. (Before
GA-380 `p` and `of` weren't sealed: a relay could make a message vanish by gluing it to the deflated one before it,
GA-375's #6.) A host that ends a session that way says `{ "t": "bye", "why": "quit" }` on its sending side, so the
device starts a new session on its next call. A session lasts at most 12 hours.

A blob's key is `HKDF-SHA256(ikm = the handshake hash, info = "hersir-blob" ‖ blob id ‖ salt)` (`Session::blob_key`):
the blob id in lowercase, then the salt's 32 bytes, which the blob's sender picks at random for each file (GA-380) and
sends in base64 as `salt` in the session message about the blob. So two files never share a key, even when Hersir Cloud
gives a blob id twice (GA-375's #4). Each side refuses a blob id it has sealed or opened before in the same session
(`Session::take_blob_key`): "That file has the id of an earlier file in this session, so Hersir didn't use it. Try
again.". *Files* below says how a blob is sealed.

## Who connects, and when

- **The doorbell**: one connection to Reverb while the computer is signed in, on `private-account.<user>` and
  `presence-account.<user>`. A host joins its devices' `private-remote.<host>.<device>` channels before presence, so a
  device that sees it come finds it listening. A dropped connection is made again, 2 seconds up to a minute apart.
- **A host's pairing that waits** asks Hersir Cloud every 3 seconds whether a device joined it (`GET /pairings/{id}`,
  404 until one did), and at once when the doorbell joins the account's channel again, as a device asks every 3 seconds
  for the host's answer (`GET /pairings/{id}/confirmation`): `pairing.joined` and `pairing.confirmed` are hints, and one
  sent while the connection to Reverb was away is lost (GA-383). Whichever finds the device first, the event or the
  asking, reads it and checks its MAC; the other then does nothing, so the host asks *Add MacBook to PC?* (or keeps a
  phone, HT-174) once. When the asking found it and the event didn't come within 5 seconds after, Hersir's log says
  `hersir: a pairing's device was found by asking Hersir Cloud; its pairing.joined event didn't come.` The asking stops
  when the pairing ends: a device found, *Add* or *Cancel*, a new code or a new slot in its place (HT-174), its 5
  minutes over, the switch turned off, or Hersir quitting.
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
- **Removing a device** on its host works there first (GA-380): its session ends at once with `bye` `removed`, it is
  marked removed (its key no longer opens a session) and its channel is left. Then Hersir Cloud removes their pair
  (`DELETE /pairs/{host}/{device}`), so Reverb refuses its channel and the device shows "This device was removed from
  PC.". When Hersir Cloud can't be reached (or this computer isn't signed in), *Remove* says "Removed here. Hersir Cloud
  is told as soon as it can be reached.", and the host tells it each time the doorbell connects and every 5 minutes
  until it has (the this-computer setting `remote_unpair_pending` keeps the list; a device paired again leaves it).

## What a paired device may do

A host and its devices are one account's own computers, paired by hand. What Remote guards against is one of them being
taken over: the rules below keep the other one safe then, and keep files from Hersir Cloud itself (end to end). They
don't take control away from you.

A device paired as `full` (every new device, since GA-381 took the choice out of pairing) may do everything you can do
on PC itself, except the host-only list below
(the terminal, the Editor, folders, what widens what agents may run, accounts, the updater, backups, Hersir Cloud's
sign-in, Use from other devices, the app and its window, and the project's and Settings' fields named in the table).
By Jefsev's choice of 1 Dec 2026 (GA-375's #3 and #7, accepted), that includes:

- approving what the Chief asks (`approve_pending_action`, `approve_pending_actions`), which may give agents more
  rights;
- changing a project's repository link and main branch (`save_project`'s `repoUrl` and `defaultBranch`).

*Board and chat only* (`board`), which only a device paired before GA-381 can have, leaves out Run, Stop, Continue and
approvals. A device's files reach the host only as
its uploads, and only those the window picked, dropped or pasted; a host's files open on a device only as downloaded
files, never as programs (*Files*).

## The allowlist (GA-373)

A device's `call` names one of the host's own commands with its arguments as the window's `invoke` sends them
(camelCase). The host checks the command against its allowlist and the device's scope **before it reads the arguments**,
then runs it with the same function as its own window, so every rule of the command holds (an approval runs once). The
allowlist is research 3.12's groups *as they are* and *need a change*, plus `project_time`, the Docs page's
`docs_index`, `docs_source` and `docs_commit`, `cloud_status` (read-only on a device's Settings) and `you_id` (*You on
another computer*): the `remote_commands!` list in `dispatch.rs`. Every other command is on its `HOST_ONLY`. Beyond the
window's commands, every device may call the session's own (`SESSION`): `remote_directory`, `remote_take_upload`,
`remote_file`, `remote_push_set` and `remote_push_kinds` (*Pushes to the phone*). An answer is `ok`, `blob` (*Files*), or `err` with a sentence
and a kind:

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
| `refused` | a `board` device (*Board and chat only*, gone from pairing for now: it didn't hold, GA-375; only a device paired before can have it): `start_run`, `stop_run`, `continue_run`, `continue_after_run_for_me`, `approve_pending_action(s)`, `discard_pending_action` | PC lets MacBook use its board and chat only: no Run, Stop, Continue or approvals. |
| `refused` | file paths in `add_files`, `check_files` and `send_chat`'s `files` that aren't the device's uploads (`remote:` paths), and `paste_clipboard_image` (the host's own clipboard) | Files from another device must be uploaded. |
| `refused` | `remote_take_upload` of a file over 100 MB | Files from another device can be up to 100 MB. |
| `failed` | `remote_take_upload` with a blob id the session had before (GA-380) | That file has the id of an earlier file in this session, so Hersir didn't use it. Try again. |
| `failed` | the command's own error; an answer over 64 MiB (one over 1 MiB goes as a blob) | the command's own sentence; PC's answer is too large to send to this device. |

`open_file` and `screenshot_bytes` are answered with the file as a blob (*Files*), not opened on the host.

A field of the two forms counts as changed when it differs from what the host has now; one left out keeps it, as the
commands do. Each write a device made (the command, and the card's identifier, the chat's title or the project's key) goes
in `remote_log` for 30 days; `remote_device_log(id)` gives the device's last 50, newest first.

## The host's events

A device sends `{ "t": "watch", "events": [...] }` to the host its window shows, with the eight events of research 5.8
(`rows-changed`, `runs-changed`, `run-events`, `chat-changed`, `chat-events`, `backups-changed`, `restore-changed`,
`update-changed`), and `{ "t": "watch", "events": [] }` to a host it no longer shows; a new session watches nothing until
the device says so. The host sends `{ "t": "event", "name", "payload" }` with the payload its own window gets.
`run-events` and `chat-events` go at most once every 250 ms per device and per run or chat, with every event since the
one before, in order; the others go at once (the same one twice in a round, once), except while that device's batch
waits: then they wait too, and go right after it (GA-396), so a turn's `chat-changed` never reaches a screen before the
turn's messages. A device emits them to its window under
their own names (`Note::Forwarded`) only while the window shows that host, and meanwhile keeps its own eight events out of
the window. Another computer's events never go on to this computer's own devices.

## The desktop as a device

The app's `invoke_handler` is `forward::handler` around `generate_handler!`'s: while the window shows another host
(`host_select(hostId)`; this computer's own id goes back to its own workspace), each command but the window's own goes to
that host with its payload (`noise::call`, at most 10 minutes), and the host's answer or sentence settles the window's
`invoke`. The window's own commands are those of `WINDOW_OWN` in `src/api.ts`: `app_info`, `exit_app`, `selftest_*`,
`tour_*`, `set_unsaved_edits`, `close_answer`, `glass_support`, the onboarding's, `dismiss_unexpected_end`,
`remote_*`, `hosts`, `host_*`, `repo_elsewhere`, `cloud_computers` and `cloud_open_account`. `paste_clipboard_image`
runs here too (`RUNS_HERE`): it reads this computer's clipboard into a file here, which `check_files` uploads. The files
of `add_files`, `check_files`, `send_chat`, `open_file` and `screenshot_bytes` are in *Files*. `tauri::ipc::Invoke`
isn't stable across Tauri's minor versions, so Tauri is pinned to 2.12 (`~2.12`).

### How long a page waits (GA-421)

- **The log**: each forwarded call writes a line at debug level in Hersir's log (`logs::debug`, in a debug build, or a
  release build started with `RUST_LOG=debug`): `forwarded list_tasks: 462406 bytes in 685 ms`, with `as a blob` and
  when its blob's id came for an answer over 1 MiB, and `refused after … ms` for a refusal.
- **Kept answers**: the window keeps the last answer of each screen's read in `READS` (`src/lib/share.ts`, at most 50,
  the least recently used dropped first), so a page opened again draws at once and asks again in the background; an
  equal answer draws nothing again. A write's notice marks a kept answer old. Another workspace (another host, this
  computer, a host back after being offline) starts with none, and nothing is kept while the window switches.
- **Measuring**: `cargo run -p gizai --example remote_perf -- <dir>` pairs a host on `prep_perf`'s workspace in
  `<dir>/data` with a device through the fake relay, each message `--delay` ms late (`FakeCloud::set_relay_delay`), and
  prints the Board's and the Chat's reads: their size, whether they came as a blob, and how long the page waits.

### You on another computer

`app_info` stays the window's own, so its `you_id` is this computer's person. "You" are a person on each host (research
3.11), so the window asks the computer it shows: `you_id` (on the allowlist for every scope) answers that host's own
person. `App.tsx` reads it each time the workspace changes (once `host_select` answered, and when the host is back) and
gives it to the sidebar, the chat (and its Waiting for you), a card, Memory, the Editor and the Terminal; on this
computer's workspace it is this computer's own again. So the PC's workspace on the MacBook shows the PC's cards in
Review and Deploy that wait for you on the PC, and counts them.

### A long chat

The Chat page asks for a chat's messages a page at a time (GA-420: `chat_messages_page`, a read on the allowlist), so a
long chat opens at once and its answer stays one session message instead of a blob over 1 MiB: the newest 100 when it
opens, the 100 before the first one shown with Show earlier messages (fewer when they are over 768 KiB of JSON together,
as tool calls with a long input can be), and at each `chat-changed` (and when the window
shows again) only the messages after the oldest one that can still change, a tool call of the chat's last answer without
its result, else after the last one. Without `before` the answer also has the cards the Chief's messages link and the
calls that put cards on hold anywhere in the chat (only what the Chat page reads of them), so the Board tab's marked cards
and the held cards under their answer don't need the whole chat. The window keeps the messages of the last 5 chats opened
(`src/lib/chatPages.ts`), so going back to one shows them before any answer comes; it lets them go when it shows another
workspace, or its host is back after being offline. `chat_messages`, the whole chat, stays as it was.

Search (HT-27: `search`, a read on the allowlist) looks through every message of the host's chats, also those no page has
loaded, and its cards, pull requests and files, in the host's own full-text index, and answers with the hits only: at most
20 per group unless asked for more (200 at most). A hit opens its chat with `chat_messages_page` and `around`, the hit's
id: that message with the 50 before it and the 50 after it.

## Files

A file between a host and a device goes through Hersir Cloud's relay as a **blob** (PROTOCOL.md, *Blobs*), sealed so the
server never sees its bytes (`crates/gizai-cloud-client/src/blob.rs`):

- **The key** is the session's: `HKDF-SHA256(ikm = the handshake hash, info = "hersir-blob" ‖ blob id ‖ salt)`, with a
  new random 32-byte salt for each file, which the session message about the blob carries in base64 (`salt`, GA-380). So
  a blob opens only in the session that sent it, and no two files share a key; one that arrives after its session ended
  is sent again (a device's upload is tried once more in its new session). Each side takes a blob id once in a session:
  a repeated one is refused, and nothing is sealed with it.
- **The sealed file** is the file cut into chunks of 4 MiB (4,194,304 bytes), the last one shorter (an empty file is one
  empty chunk), each sealed whole with AES-256-GCM, its 16-byte tag after it, one after the other. Chunk `i` (from 0) has
  the 12-byte nonce `flag ‖ 00 00 00 ‖ i as 8 bytes, big-endian`, where `flag` is `01` for the last chunk and `00` for
  the others, and no associated data: a chunk can't be changed, moved or left out, nor the file cut short. Its size is
  the file's plus 16 bytes per chunk; that is the `bytes` of `POST /relay/blobs` and of R2. In the session, `bytes` and
  `sha256` are the file's own (opened), which the receiver checks.
- **The relay**: the sender `POST /relay/blobs { to, bytes }`, `PUT`s the sealed bytes to the URL with exactly its
  headers (streamed, never all in memory), then `POST /relay/blobs/{id}/sent`; the receiver `POST …/download`, `GET`s it,
  opens and checks it, then `DELETE`s it. The server's 413 `file_too_large` is "Files from another device can be up to
  100 MB.".

### Files in: a device's file on its host (up to 100 MB)

1. The device uploads the file as a blob to the host. A file over 100 MB (104,857,600 bytes, PROTOCOL.md's) is refused
   before anything is sent: "Files from another device can be up to 100 MB.".
2. It calls `{ "t": "call", "cmd": "remote_take_upload", "args": { "blobId", "name", "bytes", "sha256", "salt" } }`
   (`salt`: the blob key's salt in base64). The host downloads, opens and checks it into
   `<data dir>/remote-uploads/<upload id>/<name>` (the name without folders or characters a file system refuses; the
   upload id a new UUIDv7) and answers `{ "path": "remote:<upload id>/<name>" }`; over 100 MB it refuses with the
   sentence above (`refused`), and without a salt with "The file's salt is missing." (`failed`).
3. The device names the file by that path in `add_files`' `paths`, `check_files`' `paths` and `send_chat`'s `files`.
   The host refuses any other path (`Files from another device must be uploaded.`), reads these from its uploads, and
   adds them as if they were added there: on a card, in the Chief's chat (the Chief gets its copy as for a file added on
   the host). `check_files` answers its `ok` files by their `remote:` paths.
4. The host deletes uploads 24 hours after they arrived (the time in the upload id): at start, every hour while the
   doorbell runs, and with each upload (`files::sweep_uploads`).

The MacBook does this for the window's own files, so its file picker, drops and pasted images work as on the PC, with
these rules (GA-380, GA-375's #1: a host whose `check_files` answer named a key in the MacBook's `~/.ssh` had it
uploaded on Send):

- **Only `check_files` uploads** the MacBook's files: the paths the window picked, dropped or pasted
  (`files::upload_checked`). A file that can't go is among its `failed` ("big.mov: Files from another device can be up
  to 100 MB."). Its answer's `ok` holds only the `remote:` paths that call sent, each once, in the host's order; any
  other path the host puts there, and anything else in its answer but its `failed` sentences, is dropped
  (`files::own_check`).
- **`send_chat` and `add_files` carry only `remote:` paths**, the ones `check_files` gave the window: any other path is
  refused with "Add the file again: it wasn't uploaded." before anything is uploaded or sent (`files::only_uploaded`).
  No files (none, or null) are fine.

### Files out: a host's file on a device

`open_file { id }`, `remote_file { fileId }` (the same, for the PWA) and `screenshot_bytes { fileId }` (a run's screenshot
only, as on the host) are answered with `{ "t": "blob", "id", "blob_id", "bytes", "sha256", "mime", "name", "salt" }`
(`name`, beyond PROTOCOL.md's message, is the file's, for the device's copy; `salt` is the blob key's, GA-380). So is an
answer over the session's 1 MiB (up to 64 MiB), with `mime` `application/json` and no `name`: the device reads it as the
call's answer. A blob message without a salt isn't read. The MacBook keeps a file in
`<data dir>/remote-files/<id>/<name>` (deleted after 24 hours too) and gives the window a screenshot's bytes as the
PC's window gets them. The file's name is the host's, so a file from a host is never a program here (GA-380, GA-375's
#5):

- **Marked as downloaded**: it gets the system's mark for a file from the internet, `com.apple.quarantine` on macOS
  (`0081;<time in hex>;Hersir;`) and a `Zone.Identifier` stream on Windows (`[ZoneTransfer]`, `ZoneId=3`), and on macOS
  and Linux no right to run (mode 0600). A mark the file system can't keep is left out, with a line in Hersir's log.
- **A file that can run is shown in its folder** instead of opened, and `open_file` answers "This file can run programs,
  so Hersir shows it in its folder instead of opening it.". The types, on every system, ignoring case: `.app`,
  `.command`, `.terminal`, `.tool`, `.workflow`, `.pkg`, `.sh`, `.exe`, `.bat`, `.cmd`, `.com`, `.ps1`, `.vbs`, `.js`,
  `.msi`, `.lnk`, `.scr`, `.hta`, `.desktop`, `.appimage` and `.run` (`files::can_run`: the type is what follows the
  name's last dot, even when that dot is its first character, so a file named `.bat` is shown too; a name's trailing
  dots and spaces don't count, as on Windows). Any other file opens in the MacBook's own app for it.

## The host's directory

A device asks a host for its directory when a session starts, and again when the host's `rows-changed` names
`projects`: `remote_directory {}` → `{ "host": { "id", "name", "app_version" }, "projects": [{ "id", "key", "name",
"color", "teamId", "repoUrl" }] }`, its projects only, no data (A3). The MacBook keeps that list, and the host's name, in
`remote_hosts.directory_json` (this computer's table, never backed up as the host's data); the rail and an offline
host's page show its projects from it.

**Names** (GA-386): each computer is renamed on itself (Settings → Hersir Cloud, *This computer's name*), which tells
Hersir Cloud at once (`PUT /devices/me` with `name`; signed out, the next sign-in's `POST /devices`). Hersir Cloud sends
no event for a rename, so the paired computers take each other's names from `GET /devices` on each reconcile: when the
doorbell connects, every 5 minutes, and on *Check again* (`pairing::take_names`, for `remote_hosts` and
`remote_devices`). The same reconcile, and each start, tells Hersir Cloud this computer's name and version when either
differs from what it has (`cloud::tell_device`), so the account's computers show the new version after an update.

`repo_elsewhere(repoUrl)` (the window's own, for the project form's note under *Folder*, A1) finds the projects of the
paired hosts' directories with the same repository: links compared as `host/owner/repo`, in lowercase, without a scheme,
user, port, `www.` or `.git` (https, ssh and `git@host:owner/repo` alike); this computer's own projects left out. Each
is `{ hostId, hostName, hostState, offlineSince, projectId, key, name }`.

## Tell me when PC is back

`host_notify_when_back(hostId, on)` (the offline page's checkbox): once the host can be used again (presence shows it
with its switch on), the MacBook shows a desktop notification "PC is back" once and forgets the request; one that is
back already when it is asked is told about at once. `on: false` takes the request back.

## Pushes to the phone (GA-399)

A host sends a paired web device (the PWA) a push when the Chief asks, answers or waits for your OK, and (HT-154) when an
agent asks to run something, a card is ready for review or a run failed, so the phone shows it while the PWA is closed. It is sealed with a key only the host and the device have: Hersir Cloud passes the bytes to
the device's push service (`POST /push`, PROTOCOL.md's *Web Push*) and can't read them. The PWA's service worker opens
it and shows the title and body; a tap opens `url` on that host.

**The device's switch**: the session command `remote_push_set { "on": true | false }` → `{ "on": true | false }`, which
any device may call (any scope), sets `remote_devices.push_on` for the calling device only. Off by default. A device
that is removed gets "This device was removed from PC." (`refused`); without a boolean `on`, "remote_push_set needs
"on": true or false." (`failed`). The PWA subscribes with Hersir Cloud itself (`PUT /devices/me/push`).

**Its switches per kind** (HT-154, the PWA's N1): under `push_on`, the master switch, each device has four switches on
each computer, for that device only. The session command `remote_push_kinds {}` → `{ "on": <push_on>, "kinds": {
"chief": true, "agentAsks": true, "review": true, "runFailed": false } }` reads them (those are the defaults, until the
device sets them); `remote_push_kinds { "kinds": { "runFailed": true } }` sets the ones it names first, and the others
keep what they were. Any device may call it (any scope). A removed device gets "This device was removed from PC."
(`refused`); a name it doesn't know or a value that isn't a boolean, "remote_push_kinds takes "kinds" with true or false
for chief, agentAsks, review or runFailed." (`failed`), and nothing changes. They are kept in the host's settings table
as `remote_push_kinds:<device id>`, this computer's own setting (`scope.rs`): no column for them.

**What sends one**: the Chief's chats, agents' questions, cards in Review and failed runs, from the same places as the
desktop's notifications (`src-tauri/src/notifications.rs`). Each goes only to a device whose switch for it is on: `chief`
for the first three, then `agentAsks`, `review` and `runFailed`.

| `kind` | When | Under | Title (PC is the host's name) | Body |
|---|---|---|---|---|
| `leadAsks` | the Chief asks you something in your chat with it, a question or an approval (as under Waiting for you) | Settings → Notifications, *The Chief asks you something in the chat* | PC: The Chief asks: *what it asks* | Question about *GA-321* / Approval for *GA-321* (no cards: Question / Approval) |
| `leadAnswered` | an answer in a chat ended, while Hersir's window on the host is hidden, minimised or not focused (as the desktop's) | *The Chief answers in a chat…* | PC: The Chief answered: *chat* (failed: PC: The Chief couldn't answer: *chat*) | the answer's start, about 160 characters (failed: why) |
| `approval` | an answer in a chat ended and the chat has calls waiting for your OK (GA-102), or cards its answers put on hold for your OK (GA-101) still on that hold, that it didn't have when its last answer ended | no switch | PC: The Chief waits for your OK: *chat* | 1 action to approve or discard / *n* actions to approve or discard; for cards GA-12 waits on hold for your OK (GA-12, GA-14 wait on hold for your OK); both with " · " between them |
| `agentAsks` | an agent's run asks you before a tool runs (HT-19, as under Waiting for you) | the phone's switch only | PC: SITE-44: Backend Agent asks to run a command | what it asks to run, about 160 characters |
| `review` | a card lands in Review and waits for your review (HT-83, HT-93: as the desktop's) | the phone's switch only | PC: GA-12 waits for your review | the card's title |
| `runFailed` | a card's run ends failed (not stopped, not timed out) | the phone's switch only (off by default); the desktop shows nothing | PC: GA-12: Backend Agent's run failed | why, about 160 characters |

The texts are the desktop's with the host's name first (GA-321's frame N); `url` is `#/chat/<chat id>`, for `leadAsks`
`#/chat?item=<item id>`, the chat at what the Chief asked (HT-7), for `agentAsks` `#/waiting/permission:<run>:<id>`,
the question under Waiting for you (HT-152), and for `review` and `runFailed` `#/task/<card id>`. What it asks, each call and each card's hold is told once. A card
on hold, the Chief's merge and *PC is back* send no pushes.

**Who gets one**: each paired device of kind `web` with push on and that kind's switch on that isn't removed and isn't
connected now (a session here, and in presence): a connected device has the session. Nothing while *Use from other devices* is off, while the
host isn't signed in to Hersir Cloud, or while Hersir quits. At most one push of a kind per device every 30 seconds; one
Hersir Cloud didn't take (any error) doesn't count, so the next one goes. Hersir Cloud's `409 no_subscription` (the
device subscribes again), `402`, `429` and any other error never reach you; all but the 409 get a line in Hersir's log.

**The push key**: `HKDF-SHA256(salt = none, ikm = X25519(the host's box key, the device's box key), info =
"hersir-push-1" ‖ host id ‖ device id)`, 32 bytes. The ids are the devices' Hersir Cloud ids, as text, in lowercase,
with nothing between them. As for the blob key, HKDF's salt is left out (RFC 5869: 32 zero bytes; WebCrypto: an empty
`salt`). The host uses its own box secret and the device's `box_pub` pinned at pairing; the device its own box secret
and the host's: X25519 gives both the same secret. A key that gives the all-zero secret is refused. The host derives it
for each push and never stores or sends it.

**The sealed body**, at most 2,048 bytes:

```
"HP1" (3 bytes) ‖ nonce (12 random bytes) ‖ AES-256-GCM(push key, nonce, JSON) with its 16-byte tag at the end, no associated data
JSON: { "kind": "leadAsks" | "leadAnswered" | "approval" | "agentAsks" | "review" | "runFailed", "title", "body", "url", "host": "<host id>" }
```

The JSON is UTF-8, its fields in that order. A push whose text would make it larger has its body cut, then its title,
with "…", and one that still wouldn't fit isn't sent: a body over 2,048 bytes is never posted. `POST /push { "to":
<device id>, "body": <base64 of the sealed body> }` → 202.

**The test vector** for the PWA's service worker is `crates/gizai-cloud-client/tests/push-vector.json`: RFC 7748's
X25519 keys (the host is Alice, the device Bob), two made-up ids, a fixed nonce, the info, the push key, the JSON and the
sealed bytes in hex and base64. `cargo run -q -p gizai-cloud-client --example push-vector` makes it again (the same
bytes each time) and checks that both sides derive the same key and that the body opens.

### On the phone (GA-400)

**The service worker** (`src/web/sw.ts`, built by `vite.config.ts` as `/sw.js`, one classic script) opens each push with
the device's X25519 key from IndexedDB and each paired computer's `box_pub` in turn (`src/web/push.ts`): AES-GCM opens
with only the right one. It always shows a notification: the computer's title and body, or, for one it can't open,
"Hersir: something on PC needs you" (with several computers, "PC or MacBook": it can't tell which). A push's data may
also be the base64 text of the sealed body, as Chrome DevTools' Push button and CDP's `ServiceWorker.deliverPushMessage`
carry only text. A tap focuses an open PWA, which switches to that computer and opens `url`; with none open, it opens
`/?hersir.host=<host id><url>`. A new subscription from the push service (`pushsubscriptionchange`) goes to
`PUT /devices/me/push` with the stored token.

**Allow notifications** (Settings, `#/settings`, from you at the foot of the side menu, HT-146) asks the browser from the tap,
subscribes with Hersir Cloud's VAPID public key, sends the subscription's JSON with `PUT /devices/me/push`, then
`remote_push_set { "on": true }` to each computer connected now; a computer that connects later is told then, at each
session. **Turn off notifications** sends `remote_push_set { "on": false }`, `DELETE /devices/me/push`, and drops the
subscription; a computer that was off then is told when it connects again. At each start with notifications on, the
subscription goes to Hersir Cloud again (it drops one a push service said is gone). Signing out from Settings turns them
off first.

**N1, Notifications** (HT-154, `#/settings/notifications`, with Back): once notifications are on, Settings has a row,
"Choose what PC sends this phone", for the computer the chip shows. N1 says "Tell me on this phone when" over four
switches (The Chief asks something, An agent asks to run something, A card is ready for review, A run failed) and "PC
sends these. Each computer has its own switches." It reads them with `remote_push_kinds {}` from that computer, and a
switch sends `remote_push_kinds { "kinds": { <its name>: true | false } }` there at once; one the computer refuses (it
is offline, or its Hersir is older) goes back, with the computer's sentence under them.

**The VAPID key** is a build setting: `VITE_VAPID_PUBLIC_KEY=<base64url public key> npm run build:web` (Hersir Cloud's
RUNBOOK, step 9; a `.env.web` file works too). A build without it says "Notifications can't be turned on in this
version of Hersir." at Allow notifications. So is the client id the PWA signs in with, `VITE_HERSIR_WEB_CLIENT_ID`
(Hersir Cloud's client *Hersir web*, its RUNBOOK, step 8); a build without it says "This build of Hersir has no Hersir
Cloud client id (VITE_HERSIR_WEB_CLIENT_ID)." at sign-in. A release sets the VAPID key from the repository's variable
`HERSIR_WEB_VAPID_PUBLIC_KEY` and the client id from `HERSIR_WEB_CLIENT_ID`: Release builds' `build web` stops without
either, and checks that the built page holds both and its service worker the VAPID key (`docs/RELEASING.md`, *The
PWA's one-time setup*).

**Installing**: `public/manifest.webmanifest` (name, 192 and 512 px icons and a maskable one, `start_url`, `display:
standalone`, the canvas colour) and `apple-touch-icon.png`; `node design/brand/make-icons.mjs` makes the icons again.
In Safari on an iPhone or iPad outside the Home Screen (`navigator.standalone === false`), where no web app gets pushes,
the sign-in screen's last line says "On iPhone, add Hersir to your Home Screen first." with Show me how, which opens I1
(HT-154): a sheet with "Add Hersir to your Home Screen", why, three steps (Tap Share in Safari's bar, Tap Add to Home
Screen, Open Hersir there and sign in) and Got it, before anything is stored. Allow notifications in Settings opens the
same sheet there. Nothing shows between pairing and the chat, or before the chat. Android and a computer's browser use
their own Install, and show no line.

**Offline**: at install the worker keeps the build's page and files in `hersir-shell-<hash of the file list>`; a page
asked for without network comes from it and says No connection (S8). The page is asked of the network first, the hashed
files come from the cache, and nothing from another origin passes through it. The dev server's worker keeps no shell.
Cloudflare should serve `/sw.js` without caching it (card 6). After pairing, the PWA asks for persistent storage.

**The chat offline, and the computer asleep (HT-150)**: on a phone the chat stays on screen, with its draft, when the
phone loses its network or the computer stops answering. A band under the top bar says why: *No connection. What is
here stays, and a new message waits on this phone.* (C6), or *PC is asleep since 14:05. The Chief answers when it
wakes.* with **Switch**, which opens Switch computer (C7; the time is when Hersir Cloud last saw it). A message written
then waits on the phone, with *Waits for the connection · Cancel* or *Waits for PC* under it, and goes by itself, in the
order written, once the phone is online and the computer connected again. The PWA keeps per computer, in localStorage
`hersir.chat.outbox`, the chat you write in, its Chief (its name, state and Runs on; never its instructions) and those
messages, so a reload keeps them; Sign out, and a computer that removed the phone, forget them. S8 and the offline page
(P12) show only where the phone kept nothing of that computer's chat. A new session with the same computer doesn't draw
the chat again: it keeps its messages and the place you scrolled to, and asks only for what changed since. The rest of
what the chat shows (what waits, the chat a push names) is asked again then, so a page opened while the computer was
still connecting shows the chat the push named once it answers.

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
byte of, replay, swap, drop or change the `p` and `of` of the next `client-m` (`tamper_next`, `Tamper::Part`), close a
device's connections (`disconnect`), end a pairing's 5 minutes (`expire_pairing`) or make new ones shorter
(`set_pairing_length`, which the host's own clock sees too, and so its `renewAt`), say whether a pairing was cancelled
(`pairing_cancelled`, HT-174: the slot a new one replaced), put another key in the next join or
confirmation (`replace_next_join_key`, `replace_next_confirm_key`), give the next blob the id of the one before it
(`repeat_next_blob_id`), send the server's events of a name to no one (`drop_events`, such as `pairing.joined`), pair a
host with a device without the pairing's calls (`add_pair`, for a web device no Hersir plays), list the phones' requests
(`pairing_requests`, HT-148), end one's 2 minutes (`expire_pairing_request`) or make new ones shorter
(`set_request_length`), put another X25519 key in the next request (`replace_next_request_key`), give a device a push
subscription without its token (`set_push_subscription`), list the pushes hosts sent with their sealed
bytes (`pushes`), play a push service that dropped a subscription (`push_gone_next`: the next push answers `409
no_subscription`), and fail the next call once (`fail_next`, such as `DELETE /pairs` for a Hersir Cloud that can't
be reached). Noise's own test vectors for `Noise_KK_25519_AESGCM_SHA256`
(cacophony's) run against `gizai_cloud_client::noise::snow` with `noise::params()`.

## The PWA against a local Hersir

`src-tauri/examples/web_host.rs` (GA-396) starts the fake Hersir Cloud, "PC" (a Hersir on a data folder of its own, its
Chief on the fake Claude Code) and "Browser", a web device paired with PC, which it writes as the PWA's test fixture:

```sh
cargo run -p gizai --example web_host -- --fixture /tmp/web/fixture.json --data /tmp/web/host
HERSIR_WEB_FIXTURE=/tmp/web/fixture.json npm run web      # the PWA at 127.0.0.1:1432, its chat on PC
```

It answers what tests read on 127.0.0.1:14396 (`--control`): `/relayed` (every `client-m` the fake relay passed on),
`/received` (every byte the fake and its R2 got over HTTP), `/blobs`, `/calls`, `/chat` (PC's chats with each message's
files and the SHA-256 of PC's copy) and `/prompts` (what the fake Claude Code was asked); HT-148: `/pair/request` (the
phone's request PC asks about, with its two numbers) and `POST /pair/request/answer?accept=true|false`,
`/pair/request/expire`, `/pair/request/length?ms=<ms>` and `/pair/request/swap-key`. `npm run test:web` runs the
specs in `e2e/web` with Playwright in Chromium and WebKit against it and against the PWA built with its fixture
(`playwright.config.ts`).
