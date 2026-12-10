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
| The switch, keep-awake, the tray's item and the events | `crates/hersir-engine/src/remote/mod.rs` |
| The window's commands for it | `src-tauri/src/commands/remote.rs` |
| The connection to Reverb (the doorbell) | `crates/hersir-engine/src/remote/doorbell.rs` |
| Pairing, `remote_devices` and `remote_hosts` | `crates/hersir-engine/src/remote/pairing.rs` |
| The sessions, calls and what ends them | `crates/hersir-engine/src/remote/noise.rs` |
| What a host runs for a device: the allowlist, the two forms' fields, `remote_log` | `src-tauri/src/remote/dispatch.rs` |
| The host's events in the session: `watch`, the 250 ms batches | `crates/hersir-engine/src/remote/events.rs` |
| The desktop as a device: the window's commands for another host, `host_select` | `crates/hersir-engine/src/remote/forward.rs`, `src-tauri/src/remote/invoke.rs` |
| Files in and out: uploads, `remote:` paths, blob answers | `crates/hersir-engine/src/remote/files.rs` |
| The host's directory, `repo_elsewhere` | `crates/hersir-engine/src/remote/directory.rs` |
| Pushes to the phone: who gets one, `remote_push_set` (GA-399) | `crates/hersir-engine/src/remote/push.rs`, `crates/hersir-engine/src/notifications.rs` |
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
  asking, reads it and checks its MAC; the other then does nothing, so the host asks *Add MacBook to PC?* once. When the
  asking found it and the event didn't come within 5 seconds after, Hersir's log says `hersir: a pairing's device was
  found by asking Hersir Cloud; its pairing.joined event didn't come.` The asking stops when the pairing ends: a device
  found, *Add* or *Cancel*, a new code, its 5 minutes over, the switch turned off, or Hersir quitting.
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
`remote_file` and `remote_push_set` (*Pushes to the phone*). An answer is `ok`, `blob` (*Files*), or `err` with a sentence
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
gives it to the sidebar, the Inbox (`TasksPage inboxFor`), the chat, a card, Memory, the Editor and the Terminal; on this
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

A host sends a paired web device (the PWA) a push when the Chief asks, answers or waits for your OK, so the phone shows
it while the PWA is closed. It is sealed with a key only the host and the device have: Hersir Cloud passes the bytes to
the device's push service (`POST /push`, PROTOCOL.md's *Web Push*) and can't read them. The PWA's service worker opens
it and shows the title and body; a tap opens `url` on that host.

**The device's switch**: the session command `remote_push_set { "on": true | false }` → `{ "on": true | false }`, which
any device may call (any scope), sets `remote_devices.push_on` for the calling device only. Off by default. A device
that is removed gets "This device was removed from PC." (`refused`); without a boolean `on`, "remote_push_set needs
"on": true or false." (`failed`). The PWA subscribes with Hersir Cloud itself (`PUT /devices/me/push`).

**What sends one**: only the Chief's chats, from the same places as the desktop's notifications
(`crates/hersir-engine/src/notifications.rs`):

| `kind` | When | Under | Title (PC is the host's name) | Body |
|---|---|---|---|---|
| `leadAsks` | the Chief starts a Question or Approval chat (the Inbox's look) | Settings → Notifications, *The Chief asks you something* | PC: The Chief asks: *chat* | Question about *GA-321* / Approval for *GA-321* (no cards: Question / Approval) |
| `leadAnswered` | an answer in a chat ended, while Hersir's window on the host is hidden, minimised or not focused (as the desktop's) | *The Chief answers in a chat…* | PC: The Chief answered: *chat* (failed: PC: The Chief couldn't answer: *chat*) | the answer's start, about 160 characters (failed: why) |
| `approval` | an answer in a chat ended and the chat has calls waiting for your OK (GA-102), or cards its answers put on hold for your OK (GA-101) still on that hold, that it didn't have when its last answer ended | no switch | PC: The Chief waits for your OK: *chat* | 1 action to approve or discard / *n* actions to approve or discard; for cards GA-12 waits on hold for your OK (GA-12, GA-14 wait on hold for your OK); both with " · " between them |

The texts are the desktop's with the host's name first (GA-321's frame N); `url` is always `#/chat/<chat id>`. Each call
and each card's hold is told once. Cards, the board and the Inbox send no pushes, and neither does *PC is back*.

**Who gets one**: each paired device of kind `web` with push on that isn't removed and isn't connected now (a session
here, and in presence): a connected device has the session. Nothing while *Use from other devices* is off, while the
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
JSON: { "kind": "leadAsks" | "leadAnswered" | "approval", "title", "body", "url": "#/chat/<id>", "host": "<host id>" }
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

**Allow notifications** (Settings, `#/settings`, from the menu the computer chip opens) asks the browser from the tap,
subscribes with Hersir Cloud's VAPID public key, sends the subscription's JSON with `PUT /devices/me/push`, then
`remote_push_set { "on": true }` to each computer connected now; a computer that connects later is told then, at each
session. **Turn off notifications** sends `remote_push_set { "on": false }`, `DELETE /devices/me/push`, and drops the
subscription; a computer that was off then is told when it connects again. At each start with notifications on, the
subscription goes to Hersir Cloud again (it drops one a push service said is gone). Signing out from Settings turns them
off first.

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
S5 (Add to Home Screen) shows at the start and after pairing until Not now (for that tab), and Allow notifications opens
it.

**Offline**: at install the worker keeps the build's page and files in `hersir-shell-<hash of the file list>`; a page
asked for without network comes from it and says No connection (S8). The page is asked of the network first, the hashed
files come from the cache, and nothing from another origin passes through it. The dev server's worker keeps no shell.
Cloudflare should serve `/sw.js` without caching it (card 6). After pairing, the PWA asks for persistent storage.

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
(`set_pairing_length`, which the host's own clock sees too), put another key in the next join or
confirmation (`replace_next_join_key`, `replace_next_confirm_key`), give the next blob the id of the one before it
(`repeat_next_blob_id`), send the server's events of a name to no one (`drop_events`, such as `pairing.joined`), pair a
host with a device without the pairing's calls (`add_pair`, for a web device no Hersir plays), give a device a push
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
files and the SHA-256 of PC's copy) and `/prompts` (what the fake Claude Code was asked). `npm run test:web` runs the
specs in `e2e/web` with Playwright in Chromium and WebKit against it and against the PWA built with its fixture
(`playwright.config.ts`).

## The terminal app on this computer (GA-404)

The terminal app (`hersir-tui`) uses the Hersir that runs on the same computer through Hersir's client API, contract C1
(`client.rs`), on the socket of its MCP server: `gizai_mcp::socket_path(&gizai_mcp::data_dir())`. It is a caller named
"Terminal" with scope "full", which reuses this page's allowlist, checks and events.

- **The key.** Hersir makes the terminal key the first time it starts, with no switch, and keeps it only in the
  keychain: service `Hersir`, account `terminal:` + `gizai_mcp::data_dir_key(&data_dir)` (`gizai_mcp::paths`). The
  database keeps its sha256 as a lasting token with the scope `{"client": "terminal"}`, when it was made, and when it
  was last used (this computer's setting `terminal_key_used`). `terminal_client_status` answers its fingerprint (16 hex
  characters), `madeAt` and `lastUsedAt`; `terminal_client_new_key` replaces it, refuses the old one at once and ends
  the connections that used it. Neither answers the key. It carries your full rights over this Hersir: a secret, like a
  GitHub token.
- **The hello.** `{"token", "protocol": "hersir-client/1", "app": "hersir-tui <version>"}`; a hello without `protocol`
  is MCP's, as before. Hersir answers `{"ok": true, "version", "host", "you_id", "min_client"}`, or `{"ok": false,
  "error"}` and closes: for another key (a chat turn's, Claude Desktop's, a replaced one), another protocol, or a
  hersir-tui older than `min_client`.
- **Then JSON-RPC 2.0 lines.** `call {cmd, args}` answers as the window's `invoke`, or with the error `{"code": 1,
  "message", "data": {"kind"}}`. `watch {events}` answers `{}`; then `{"method": "event", "params": {"name",
  "payload"}}` for this page's eight events and `terminals-changed`, batched as a device's are; a new `watch` replaces
  the list. `attach {id}` answers `{}`; then `terminal-output {id, seq, data}` (base64, `seq` from 1), and `detach {id}`
  stops it. Input, size and flow control are the calls `terminal_input`, `terminal_resize` and `terminal_ack`, run in
  the order they came. `open_file` and `screenshot_bytes` answer `{"path", "mime"}`: the file Hersir keeps, not a copy.
- **One place at a time (GA-423).** A terminal shows in the place that attached last: the window or a client.
  `terminals-changed` and `terminal_list` give each terminal's `attachedTo`: `"window"`, `"hersir-tui"` or null. A
  client's `attach` takes the terminal from the window or another client, and the window's attach takes it back; the
  client that loses it gets `{"method": "terminal-taken", "params": {"id", "by": "window" | "hersir-tui"}}` and no more
  `terminal-output` for it. `detach`, and the connection's end, free what the client still has at once (`attachedTo`
  null), also when the terminal prints nothing; the window then takes it back by itself. A client's `detach` or end
  changes nothing for a terminal another place took since. A Chief's session that `chief_terminal_open` starts is
  listed with `attachedTo` `"hersir-tui"` from the start, so the window doesn't take it before the client's `attach`
  comes; when no `attach` comes within 10 seconds, it shows nowhere (null).
- **What it may call.** The allowlist as a full device, and `LOCAL` (`dispatch.rs`): every command of `HOST_ONLY` but
  the window's own. None of a device's argument checks apply: it runs on this computer, as you. A device still gets
  `host_only` for every command of `LOCAL`.
- **The Chief in a terminal (GA-407, contract C2).** `chief_terminal_open {cols, rows, runsOn, fresh, name}` starts the
  Chief's CLI (Claude Code or Codex: the chat's Runs on, or `runsOn` by its name in Settings → Coding CLIs) in a terminal
  named "Chief", in `<data>/lead` (`chief_terminal.rs`), and answers `{"id", "threadId", "runsOn", "resumed": false,
  "name": null}`; `attach` and the terminal calls work on it as on any terminal. It continues the chat's last session
  unless `fresh`. While it runs it answers that one with `resumed: true`; another CLI or `fresh: true` fails with "The
  Chief already runs in a terminal on `<CLI>`: end that session first.", with the CLI's name, like Claude Code.
  `chief_terminal_thread {name}` answers `{"threadId", "terminalId", "runsOn", "name"}`, `terminalId` and `runsOn` null
  when that session doesn't run. Its chat refuses `send_chat`, `send_chat_queue` and `answer_chat_on`. Its calls that
  wait for Approve are that chat's `pending_actions`, approved or discarded as any chat's; each one kept, approved or
  discarded comes with `chat-changed`. With the Chief's tools from outside Hersir on Auto (GA-418) its calls don't wait
  for that, as in any chat ([Auto](features/chief.md#auto)): only an agent change that needs your OK does.
- **Its sessions (GA-431).** `name` picks the session: null, missing or `""` is the default one above (`"name": null` in
  the answers); a name like `DSO` (`hersir chief DSO`) is a session of its own, beside the others, with its own terminal
  (`Chief · <name>` in `terminal_list`), its own chat (`Chief in the terminal · <name>`, which refuses a message with
  "This chat is the Chief in the terminal: answer there (`hersir chief <name>`).") and its own session, key, MCP config
  and usage; everything above holds for each session on its own, and the answers name it as it was spelled first. A
  name is 1 to 24 letters, digits, `-`, `_` or `.`; two names that differ only in case are the same session; `open`,
  `resume`, `start`, `stop` and `new` aren't names, in any case. Else it fails with "A session's name is 1 to 24
  letters, digits, -, _ or ., and not open, resume, start, stop or new." A tenth session fails with "Nine sessions of
  the Chief run already: end one first.", and a second one on Codex with "The Chief already runs on Codex in the
  session `<name>`: on Codex one session runs at a time, so end that one first." (`Chief` for the default).
  `chief_terminal_list {}` answers `[{"name", "threadId", "terminalId", "runsOn"}]`: the sessions that run now, the
  default first, then in the order they were opened. A device gets `host_only` for all three commands.

| Kind | When | Sentence |
|---|---|---|
| `unknown` | a command this Hersir doesn't know | Update Hersir to do this from the terminal. |
| `host_only` | the Editor and cards by hand, `docs_serve`, the hosts this computer shows (`hosts`, `host_*`, `repo_elsewhere`), self-tests, the tour, the window's own (`glass_support`, `set_unsaved_edits`, `close_answer`, `dismiss_unexpected_end`) and the onboarding's end | This can only be done in Hersir's window. |
| `refused` | any message after the key was replaced (the connection ends) | The terminal key was replaced: connect again with the new one. |
| `failed` | the command's own error | the command's own sentence |

Its writes go in `remote_log` under the id `terminal`: `remote_device_log("terminal")` lists them. `hersir --background`
starts Hersir with its window hidden (*install.md*), so the terminal app can start the Hersir it uses.

The client's side (GA-406) is `crates/hersir-tui/src/client.rs`: how hersir-tui finds Hersir, starts it, stays live and
reconnects is in `design/terminal.md` under Connecting.
