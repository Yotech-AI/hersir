# Hersir on your other computers: the account's devices, the session, what a device may do, and files

A project lives on its **host**, the computer that made it. Another device signed in to the same Hersir Cloud account (a
**device**: another computer's Hersir, or the PWA at app.hersir.dev) sends the host's own commands through Hersir Cloud,
end to end encrypted; the host runs them as if they were clicked there. Nothing is copied to the device. **The same
account is the trust** (HT-176): every device signed in to your Hersir Cloud account (its sign-in is the check) is
connected to the others at once. Nothing pairs them: no QR code, no `HP-` code, no *Add … to PC?* question. The
server's side is Hersir Cloud's `PROTOCOL.md`, *The relay*; the plan is `docs/research/hersir-cloud-personal.md`, 3.11 to
3.13, 3.15 and 5.8. This page is what the server leaves to the apps, as GA-325, GA-373 and GA-374 built it, GA-380 made it
safer (GA-375's security check) and HT-176 made it the account's: what the PWA (the web client) has to do the same way.
PROTOCOL.md still describes the frame and the blob key from before GA-380; the server only relays them, and this page has
them as they are now.

| Part | Where |
|---|---|
| The relay's calls, the Noise session and its frames, the Pusher-protocol client | `crates/gizai-cloud-client/src/{relay,noise,pusher}.rs` |
| A blob: its sealing, upload and download | `crates/gizai-cloud-client/src/blob.rs` |
| The fake Hersir Cloud's relay, its blobs and Reverb, `device.added` and `device.removed` | `crates/gizai-cloud-client/src/fake_relay.rs` |
| The switch, keep-awake, the tray, the commands and events | `src-tauri/src/remote/mod.rs` |
| The connection to Reverb (the doorbell) | `src-tauri/src/remote/doorbell.rs` |
| The account's devices: `remote_devices` and `remote_hosts` from `GET /devices`, Remove from account (HT-176) | `src-tauri/src/remote/account.rs` |
| Settings → Use from other devices: the switch and the account's devices | `src/components/RemoteSettings.tsx` |
| The PWA as a device: the account's computers, the switcher, every computer's projects (HT-178) | `src/web/pair.ts`, `src/web/main.ts`, `src/web/client.ts`, `src/web/Projects.tsx` |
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

*Use from other devices* is a this-computer setting, `remote_on`, **on by default** (HT-176): on unless it was turned off
on this computer, also for a computer that had never set it before the update. Turning it off is how you keep a computer
to itself. Hersir Cloud hears it (`PUT /devices/me { remote_on }`). Each sign-in sets it off there, so each time the
doorbell connects it reads the account's devices and tells it again when Hersir Cloud's differs, before it joins presence;
a connect with nothing changed sends nothing (GA-386). Only while it is on does a host join its devices' channels and
answer their sessions. Off: each session ends with `{ "t": "bye", "why": "remote_off" }`. The tray menu has the switch
too: *Remote use: on · Turn off*.

While it is on and this computer is signed in to Hersir Cloud, Hersir asks the system to keep the computer awake (not its
screen): systemd-inhibit's idle and sleep locks over D-Bus on Linux, an IOKit assertion on macOS,
`SetThreadExecutionState` on Windows (the `keepawake` crate). `remote_keep_awake` turns that off; without it, it is on for
a computer without a battery and off on a laptop. A computer that isn't signed in can't be reached, so it isn't kept awake
for it.

## The account's devices (HT-176)

Every device of the account is trusted by every computer of it. A computer keeps them in two tables
(`src-tauri/src/remote/account.rs`, schema 26, no migration: A8):

- **`remote_devices`** (this computer as a host): every other device of the account that isn't removed, desktop or web,
  with its name and the keys Hersir Cloud lists. A session from one of them is answered (Noise KK with that key) while the
  switch is on. A device kept as `board` before GA-381 keeps it; every other one is `full`.
- **`remote_hosts`** (this computer as a device): every other `desktop` of the account. The rail and Settings →
  Computers show them, and a session starts with each that is online with its switch on.

Both are filled from `GET /devices` (`account::refresh`): each time the doorbell connects (so at each start, before the
sessions' channels and presence are joined), on `device.added` and `device.removed`, when a device joins presence that
isn't known here yet (its `device.added` was lost), every 5 minutes, and on *Check again*. A device that is gone from the
list, or listed as removed, is gone here at once: as a host's device its session ends with `bye` `removed`, it is marked
removed (`removed_at`: its key no longer opens a session) and its channel is left; as a host it leaves the list, and a call
on its way to it fails with "PC is no longer signed in to your Hersir Cloud account.". A device whose keys changed (it
signed in again) starts a new session. The same read gives the computers their names (GA-386).

**Settings → Hersir Cloud → Use from other devices** lists the account's other devices: name, kind (desktop or phone),
and *connected now*, *online* or *last seen* (its last session here or its last call to Hersir Cloud, whichever came
later), each with **Last actions** and **Remove from account**: `DELETE /devices/{id}` (`remote_remove_device`), which
signs that device out of Hersir Cloud; then its sessions end at once here, and Hersir Cloud tells the account's other
devices with `device.removed`. Settings → Hersir Cloud's own list of computers removes one the same way. A device signed
in again is trusted again.

**What Hersir Cloud does** (PROTOCOL.md, *The relay*):

- `GET /api/v1/devices` lists every device of the account, not removed, with `id`, `name`, `kind`, `online`,
  `remote_on`, `last_seen_at`, `box_pub` and `sign_pub`. A device registers its keys at sign-in (`POST /devices`).
- The relay (`relay/blobs`, `push`, Reverb `private-remote.<host>.<device>`) accepts any two devices of the same account
  that aren't removed. No pair is needed.
- `device.added { id }` and `device.removed { id }` are sent on `private-account.<user>`.
- The pairings and pairs routes may stay on Hersir Cloud for older builds; this build doesn't call them.

## The session

`Noise_KK_25519_AESGCM_SHA256` (`snow`), the prologue `"hersir-remote/1" ‖ host id ‖ device id` (ids in lowercase), the
device starting; each side's static key is its X25519 key as Hersir Cloud's `GET /devices` lists it (HT-176). The payloads are PROTOCOL.md's: the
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
  `presence-account.<user>`. Each time it connects it reads the account's devices first (`GET /devices`), then a host
  joins its devices' `private-remote.<host>.<device>` channels before presence, so a device that sees it come finds it
  listening. A dropped connection is made again, 2 seconds up to a minute apart.
- **A device** starts a session when a computer of its account is online with its switch on (presence), when Hersir
  Cloud lists a new one, on *Check again* and on a call; a handshake without an answer in 10 seconds shows the host
  offline. After a `bye` it waits a minute before it starts one by itself; a call starts one at once, and so does the
  host joining presence again after it had left (it quit and started again, or signed out and in again).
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
- **Removing a device** (*Remove from account*, HT-176) is Hersir Cloud's `DELETE /devices/{id}` first, which signs it
  out; then this computer ends its session at once with `bye` `removed`, marks it removed and leaves its channel, and the
  account's other computers do the same on `device.removed`. Without Hersir Cloud nothing is removed: Remove says Hersir
  Cloud's sentence. A device removed while a computer's connection to Reverb was away is found at its next read of
  `GET /devices`.
- **A computer the account lists is never refused as not signed in.** Picking it, *Check again* and *Tell me when PC is
  back* look a computer this one doesn't know yet up on Hersir Cloud first (`GET /devices`, `account::host_now`): its
  `device.added` may have been lost, or it signed in a moment ago. Only one Hersir Cloud doesn't list gets "That
  computer isn't signed in to your Hersir Cloud account."; a listed one that is asleep or off gets "PC is offline.".
- **A computer signed out of Hersir Cloud** (signed out, or its token ran out and Hersir Cloud answers 401) leaves Reverb
  within a second: its devices' sessions end with `bye` `quit`, its own sessions with its hosts with `bye`, and the
  doorbell closes, so it leaves presence and the account's other devices show it offline, not on. Its Settings → Use
  from other devices says *Signed out of Hersir Cloud* with **Sign in**, whatever the switch says; once it is signed in
  again the doorbell connects and it is back. A computer removed from the account while its connection to Reverb was
  away is signed out when it connects again and Hersir Cloud refuses its account's channel with a 401.

## What a device of the account may do

A host and its devices are one account's own devices, each signed in to it. What Remote guards against is one of
them being taken over: the rules below keep the other one safe then, and keep files from Hersir Cloud itself (end to end). They
don't take control away from you.

A `full` device (every device of the account, since HT-176) may do everything you can do
on PC itself, except the host-only list below
(the terminal, the Editor, folders, what widens what agents may run, accounts, the updater, backups, Hersir Cloud's
sign-in, Use from other devices, the app and its window, and the project's and Settings' fields named in the table).
By Jefsev's choice of 1 Dec 2026 (GA-375's #3 and #7, accepted), that includes:

- approving what the Chief asks (`approve_pending_action`, `approve_pending_actions`), which may give agents more
  rights;
- changing a project's repository link and main branch (`save_project`'s `repoUrl` and `defaultBranch`).

*Board and chat only* (`board`), which only a device kept so before GA-381 can have, leaves out Run, Stop, Continue and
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
| `refused` | a `board` device (*Board and chat only*: it didn't hold, GA-375; only a device kept so before GA-381 can have it): `start_run`, `stop_run`, `continue_run`, `continue_after_run_for_me`, `approve_pending_action(s)`, `discard_pending_action` | PC lets MacBook use its board and chat only: no Run, Stop, Continue or approvals. |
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

## The PWA as a device (HT-178)

On app.hersir.dev, **signed in means connected**, in a phone's Home Screen app and in a computer's browser alike. The
PWA does what a desktop does as a device (*The account's devices*), from `GET /devices` (`src/web/pair.ts`
`computers`, `src/web/main.ts`):

- **The account's computers** are every device of kind `desktop` that isn't this browser. Each comes with the keys it
  registered at sign-in, and a session starts with each one that is online with Use from other devices on, with those
  keys. Nothing is picked or paired: there are no P1 to P6 screens, no request for a computer to answer, no two
  numbers and no QR link. The switcher (*Switch computer*, from the chip or the computer's name over the chat) and the
  sessions read the same list, so a computer the switcher lists as on is never refused as not signed in. The
  switcher only chooses which computer's chat you see.
- **When it is read**: at each start, on `device.added`, `device.removed` and the account's other `device.` events
  (`device.online`, `device.offline`), at each new connection to Reverb, every 5 minutes, when the app shows again,
  when the switcher opens and on *Check again*; with no computer yet, also every 15 seconds. A computer that is new
  in the list gets a session, one that left loses it (and the chat moves to another one), and one whose keys changed
  (it signed in again) starts a new one.
- **Kept on the device** (IndexedDB `hosts`): the list as last read, with each computer's projects as it last told them
  (`remote_directory`, read when its session comes up and when its `rows-changed` names `projects`). A reload, a tab
  opened again, a browser started again or a phone back from sleep shows them and connects at once, before the list
  is read again. Only Sign out, or this browser removed from the account (401 `removed`), forgets them. Signed in,
  the PWA asks the browser to keep its storage (`navigator.storage.persist()`). It opens on the computer in the
  address (`?hersir.host=`), else the one picked last in this browser (localStorage `hersir-last-computer`, unless it
  is signed out now), else the first in the list, and writes that one in the address.
- **States in the switcher**: On; Asleep since when Hersir Cloud last saw it (or since this page lost it, for one it
  was connected to), asked again every 30 seconds while its chat shows and on `device.online`; Remote use off; and
  for a computer the account lists as removed (`revoked_at`) or without keys, "Signed out. Sign in on that computer.",
  which is never tried. Its page says "PC is signed out" and "Sign in to Hersir on PC with the same account. It shows
  up here by itself.", with no button; one signed out while its chat shows gets that page, never the band (P13).
- **Projects of every computer together**: the side menu (☰) has Projects, each computer's projects in the switcher's
  order, each with a small label with its computer's name: the desktop's own label (*Which computer*), plain small grey
  text, cut with … when the name is long. The projects of a computer that can't be reached now sit
  under one line, "PC is offline · last seen 14:05" (or why else). A project opens its read-only board on a phone, on
  its own computer, and that computer's chat at 600 px and wider.
- **Chat messages from another device** (HT-179) have that device's label over them, by the desktop's rule
  (*Which computer*): another phone or browser by its name, and a message typed on the computer itself by the name of
  the computer whose chat you see. A message sent from this browser has none.
- **No computer on the account**: one sentence, "Sign in to Hersir on your computer with the same account. It shows up
  here by itself.", and no button; the computer shows up there by itself once it signs in.
- **An old pairing link** (`/pair#…`): its part after `#` leaves the address before anything else and is never read;
  the app opens and says "Pairing isn't needed any more. You're connected once you're signed in."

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
- **Measuring**: `cargo run -p gizai --example remote_perf -- <dir>` connects a host on `prep_perf`'s workspace in
  `<dir>/data` and a device of the same account through the fake relay, each message `--delay` ms late (`FakeCloud::set_relay_delay`), and
  prints the Board's and the Chat's reads: their size, whether they came as a blob, and how long the page waits.

### You on another computer

`app_info` stays the window's own, so its `you_id` is this computer's person. "You" are a person on each host (research
3.11), so the window asks the computer it shows: `you_id` (on the allowlist for every scope) answers that host's own
person. `App.tsx` reads it each time the workspace changes (once `host_select` answered, and when the host is back) and
gives it to the sidebar, the chat (and its Waiting for you), a card, Memory, the Editor and the Terminal; on this
computer's workspace it is this computer's own again. So the PC's workspace on the MacBook shows the PC's cards in
Review and Deploy that wait for you on the PC, and counts them.

### Which computer (HT-177)

One small label with a computer's name as Hersir Cloud lists it ("linux pc"), in the look of Teams' claim label (Meta xs
in text-3, no box: `ComputerLabel.tsx`), says which computer a thing is on. Only things from another computer have one;
this computer's own have none.

- **The rail** lists every computer's projects under Projects, this computer's first, then the others in the hosts'
  order: the computer the window shows with its own rows, every other one from its directory, with its label. A click
  opens the project on its computer at once (`lib/hosts.ts` `openOn`: `host_select`, then the route), with no Switch
  computer step first; a computer that can't be used keeps its projects there, grayed with the offline icon, and opens
  its offline page. Settings → Hersir Cloud → Computers stays, with each computer's state.
- **The board**: on another computer's workspace each card has that computer's label (the Tasks page's board, last in its
  quiet line; the chat's Board tab, before the assignee).
- **The top of a project** on another computer says "Runs on linux pc" after its name; while that computer is offline, its
  offline page's top bar is the project's, with "linux pc is offline · last seen 09:12".
- **The chat**: the host keeps the device a message came from. `dispatch` sets `send_chat`'s and `message_coordinator`'s
  `fromDevice` to the calling device's id and name, whatever the device sent, and the message's meta keeps it as
  `device: { id, name }` (`gizai_core::chat::with_device`), sent or queued; the window never sends it, so a message typed
  on the host has none. The Chief's and a Coordinator's chat show the label over a message of yours whose device isn't
  this computer: its `device`, or, on another computer's workspace, that computer for a message typed there
  (`lib/remote.ts` `messageDevice`). No new column: the meta holds it.
- **On app.hersir.dev** (HT-179) the chat has the same labels, sent or queued, in any chat it shows. There every computer
  is another one, so "this device" is the browser: `main.ts` gives its own device id (`client.ts` `deviceId`) to
  `lib/webApp.ts` (`setWebDevice`), and `messageDevice` compares with that, ignoring upper and lower case. The browser
  isn't added to the hosts, so *Switch computer*, Projects and the computer the app opens on don't list it. A message on
  its way (*Sending…*) has no label, and none once it is sent: the host's copy names this browser. The side menu's
  Projects use the same label, at the web app's smallest text size (13 px); there every project has one.
- **A message without a device** counts as typed on the computer whose chat it is in. That includes one sent from another
  device before that computer had HT-177: nothing says where it came from.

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
no event for a rename, so the account's computers take each other's names from `GET /devices` on each read (*The
account's devices*: when the doorbell connects, every 5 minutes, and on *Check again*; `account::refresh`, for
`remote_hosts` and `remote_devices`). The same reconcile, and each start, tells Hersir Cloud this computer's name and version when either
differs from what it has (`cloud::tell_device`), so the account's computers show the new version after an update.

`repo_elsewhere(repoUrl)` (the window's own, for the project form's note under *Folder*, A1) finds the projects of the
account's hosts' directories with the same repository: links compared as `host/owner/repo`, in lowercase, without a scheme,
user, port, `www.` or `.git` (https, ssh and `git@host:owner/repo` alike); this computer's own projects left out. Each
is `{ hostId, hostName, hostState, offlineSince, projectId, key, name }`.

## Tell me when PC is back

`host_notify_when_back(hostId, on)` (the offline page's checkbox): once the host can be used again (presence shows it
with its switch on), the MacBook shows a desktop notification "PC is back" once and forgets the request; one that is
back already when it is asked is told about at once. `on: false` takes the request back.

## Pushes to the phone (GA-399)

A host sends a web device of its account (the PWA) a push when the Chief asks, answers or waits for your OK, and (HT-154) when an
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

**Who gets one**: each device of the account of kind `web` with push on and that kind's switch on that isn't removed and isn't
connected now (a session here, and in presence): a connected device has the session. Nothing while *Use from other devices* is off, while the
host isn't signed in to Hersir Cloud, or while Hersir quits. At most one push of a kind per device every 30 seconds; one
Hersir Cloud didn't take (any error) doesn't count, so the next one goes. Hersir Cloud's `409 no_subscription` (the
device subscribes again), `402`, `429` and any other error never reach you; all but the 409 get a line in Hersir's log.

**The push key**: `HKDF-SHA256(salt = none, ikm = X25519(the host's box key, the device's box key), info =
"hersir-push-1" ‖ host id ‖ device id)`, 32 bytes. The ids are the devices' Hersir Cloud ids, as text, in lowercase,
with nothing between them. As for the blob key, HKDF's salt is left out (RFC 5869: 32 zero bytes; WebCrypto: an empty
`salt`). The host uses its own box secret and the device's `box_pub` as `GET /devices` lists it; the device its own box secret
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
the device's X25519 key from IndexedDB and each of the account's computers' `box_pub` in turn (`src/web/push.ts`): AES-GCM opens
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
PWA's one-time setup*). `VITE_HERSIR_AUDIT_KEY`, from `HERSIR_WEB_AUDIT_KEY`, is the public key of Hersir Cloud's audit
log, for Teams: a build without it can't check the log's signature, and its audit page says so (`docs/teams.md`).

**Signing in** (`src/web/signin.ts`, HT-172): Continue with Google sends `/oauth/authorize?…&via=google`, Continue with
email `…&via=email`. The sign-in on its way (the PKCE verifier and the state) waits in localStorage under
`hersir-sign-in:<state>`, not in sessionStorage, so it is found when Hersir Cloud's answer opens in another tab (Brave,
Safari); it goes once used, or after 30 minutes. A refusal (`/callback?error=…`) shows one sentence of the PWA's own and
one button, the way it started, and never A1 again. Nothing depends on cookies: every call to Hersir Cloud and Reverb
sends the token, without credentials.

**One authorize request** (HT-173): `authorizeUrl` in `src/web/signin.ts` builds the only `/oauth/authorize` address
the PWA sends: A1's two ways, A5, A6, an invite opened before signing in (it waits in this tab's sessionStorage, not in
the address) and each button after a refusal all start there, always with `code_challenge` and
`code_challenge_method=S256`. There is no `plain`. A browser without `crypto.subtle` (a page that isn't a secure
context, or an old WebKit) can't make the challenge, nor the device's X25519 and Ed25519 keys, so the tab stays and
says "This browser can't sign in to Hersir safely. Open app.hersir.dev in Safari." A return to `/callback` that no
sign-in on its way in this browser matches, and a sign-in that didn't come back within 30 minutes, show "That sign-in
was started elsewhere or too long ago. Sign in again." with the one way it started, not A1 with nothing said. Hersir
Cloud's "Hersir Cloud only accepts PKCE with code_challenge_method=S256." comes from a request that lost its query
after the PWA sent it; Hersir Cloud logs which query keys a refused authorize had (HC-24).

**Brave** (HT-172): signing in and Reverb need no third-party cookie or storage. app.hersir.dev and cloud.hersir.dev are
one site (hersir.dev), signing in is the tab going to Hersir Cloud and back, and nothing runs in a frame. The service
worker leaves other origins alone, and the CSP limits what the page loads and connects to, not where the tab goes. What
Brave on a phone hit before HT-172: Hersir Cloud's answer, after Google, opened in another tab or context, whose
sessionStorage was empty, so the sign-in on its way was lost and A1 came back. Shields' *Forget me when I close this
site* deletes the phone's device and keys when the tab closes, so it has to sign in again.

**Installing**: `public/manifest.webmanifest` (name, 192 and 512 px icons and a maskable one, `start_url`, `display:
standalone`, the canvas colour) and `apple-touch-icon.png`; `node design/brand/make-icons.mjs` makes the icons again.
In Safari on an iPhone or iPad outside the Home Screen (`navigator.standalone === false`), where no web app gets pushes
and the Home Screen app keeps its own storage apart from Safari's, adding to the Home Screen is the sign-in screen's
first step (HT-172): "Add Hersir to your Home Screen first. Signing in here doesn't carry over to it." with Show me
how, which opens I1 (HT-154), and under it "Sign in here anyway" with the two ways in, as the second choice. I1 is a
sheet with "Add Hersir to your Home Screen", why, three steps (Tap Share in Safari's bar, Tap Add to Home
Screen, Open Hersir there and sign in) and Got it, before anything is stored. Allow notifications in Settings opens the
same sheet there. Nothing shows between sign-in and the chat, or before the chat. Android and a computer's browser use
their own Install, and show no line.

**Offline**: at install the worker keeps the build's page and files in `hersir-shell-<hash of the file list>`; a page
asked for without network comes from it and says No connection (S8). The page is asked of the network first, the hashed
files come from the cache, and nothing from another origin passes through it. `/callback`, the way back from signing
in, never comes from the cache either (HT-173). The dev server's worker keeps no shell.
Cloudflare should serve `/sw.js` without caching it (card 6). After sign-in, the PWA asks for persistent storage.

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

The fake's Reverb is on its own port (`ws://127.0.0.1:8787/app/<key>`). A debug build with
`HERSIR_CLOUD_SIGN_IN_AS=<email>` too signs in without a browser, as that email's account (HT-160): the headless UI
test's Teams steps start two Hersirs that way (`scripts/teams-cage.sh`, docs/teams.md → Teams in the UI test), with
`fake-cloud --control 0` to set up workspaces and members from a script. Against Hersir Cloud run locally (`php artisan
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
device's connections (`disconnect`), give the next blob the id of the one before it (`repeat_next_blob_id`), send the
server's events of a name to no one (`drop_events`, such as `device.added`), give a device a push
subscription without its token (`set_push_subscription`), list the pushes hosts sent with their sealed
bytes (`pushes`), play a push service that dropped a subscription (`push_gone_next`: the next push answers `409
no_subscription`), and fail the next call once (`fail_next`, such as `DELETE /devices/{id}` for a Hersir Cloud that can't
be reached). Every device the fake registers is on its account at once: it hears `device.added` on
`private-account.<user>`, and a device the fake removes (`DELETE /devices/{id}`, `remove_device`) is sent
`device.removed`, leaves its `private-remote.*` channels and loses its connections. The relay passes blobs, pushes and
`client-m` between any two devices of one account that aren't removed (HT-176); nothing pairs them.
Noise's own test vectors for `Noise_KK_25519_AESGCM_SHA256`
(cacophony's) run against `gizai_cloud_client::noise::snow` with `noise::params()`.

## The PWA against a local Hersir

`src-tauri/examples/web_host.rs` (GA-396) starts the fake Hersir Cloud, "PC" (a Hersir on a data folder of its own, its
Chief on the fake Claude Code) and "Browser", a web device signed in to PC's account, which it writes as the PWA's test fixture:

```sh
cargo run -p gizai --example web_host -- --fixture /tmp/web/fixture.json --data /tmp/web/host
HERSIR_WEB_FIXTURE=/tmp/web/fixture.json npm run web      # the PWA at 127.0.0.1:1432, its chat on PC
```

It answers what tests read on 127.0.0.1:14396 (`--control`): `/relayed` (every `client-m` the fake relay passed on),
`/received` (every byte the fake and its R2 got over HTTP), `/blobs`, `/calls`, `/chat` (PC's chats with each message's
files and the SHA-256 of PC's copy) and `/prompts` (what the fake Claude Code was asked); `/devices` (PC's devices) and
`POST /remove?device=<id>` (Remove from account on PC) and `POST /revoke?device=<id>` (the fake removes it, as another
device would). `npm run test:web` runs the
specs in `e2e/web` with Playwright in Chromium and WebKit against it and against the PWA built with its fixture
(`playwright.config.ts`).
