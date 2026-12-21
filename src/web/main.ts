// The PWA (GA-396, GA-397; research 3.13, 3.14 and 5.8): the Chief's chat at app.hersir.dev, worked by your computers over
// end-to-end encrypted sessions. `npm run build:web` builds it from web.html, which starts here, into static files
// (dist-web).
//
// Where it starts (GA-397):
// - `/callback?code=…&state=…`: back from Hersir Cloud's sign-in (signin.ts): the code is traded, this device registered
//   and stored, and the address is `/` again at once;
// - `/pair#p=…&h=…&s=…`: a computer's QR link (pairing.ts): the part after `#` is taken out of the address before anything
//   else, so no request, history entry or reload carries it; while signing in first it waits in this browser's
//   localStorage until its pairing ends (HT-172: a sign-in can come back in another tab, whose sessionStorage is empty);
// - then: not signed in → A1; the sign-in ran out → A5; a pairing link → its pairing; no computers yet → P1, Pick a
//   computer (HT-148: P1 is skipped with one, and P2 shows the two numbers the computer asks with); else the chat of the
//   computer the chip shows.
//
// HT-147: a token that ran out or that Hersir Cloud refused (401 `signed_out`) costs no pairing: the device keeps its keys
// and its computers and shows A5, and signing in again registers the same device (signin.ts, `Kept`), so they're back.
// Only Sign out forgets them (Settings' S2, then A6), as a device removed on the account page (401 `removed`) does (A1
// with GA-321's sentence).
//
// GA-400: the service worker (sw.ts: the app shell offline, and the computers' sealed pushes) is registered first.
// HT-154: Safari on an iPhone outside the Home Screen says so on A1, which opens I1 (Add to Home Screen) before anything
// is stored; nothing shows between pairing and the chat any more, or before the chat. HT-172: there, adding to the Home
// Screen is A1's first step, and signing in the second choice. A sign-in Hersir Cloud refused (`/callback?error=…`)
// shows its sentence and the one way it started (SignInFailed), not A1 again.
// Notifications (notify.ts, Settings' S6 and S7): with them on, each computer is told so (`remote_push_set`) as its session
// comes up; one that was off when they were turned off is told when it comes back. HT-154: N1 reads and sets the switches
// per kind the computer the chip shows has for this phone (`remote_push_kinds`). A tap on a notification while the PWA
// is open switches to that computer and opens the chat (the worker's `hersir-open` message).
//
// Tauri's mockIPC (as src/browser/main.ts uses it) sends every `invoke` of the app's screens to `call` for the selected
// computer (client.ts), and answers the plugins' commands in the browser (shims.ts) and the window's own commands (the
// hosts) here. The selected computer's events come through its session and are emitted to the screens under their names.
import { createElement, useEffect, useMemo, useState } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { applyAppearance, getAppearance } from "../lib/appearance";
import { HOST_PARAM, select } from "../lib/hosts";
import { markWebApp, setFileUploader } from "../lib/webApp";
import type { Host } from "../types";
import { APP_VERSION, Client, WATCH, offline, removed, type BlobAnswer } from "./client";
import {
  DEFAULT_SERVER, dropToken, forgetDevice, forgetHost, installFixture, lapsed, loadDevice, saveRegistered, saveSignedInAgain, saveToken,
  type DeviceFixture, type WebDevice, type WebHost,
} from "./device";
import type { CloudError } from "./errors";
import { fromBase64 } from "./noise";
import {
  CantAskYet, Cancelled, NotPaired, askComputer, cloud, computers, pair, pairedHosts, pairingEnds, signedOut, whoShowed, type Asked,
  type Computer, type NotPairedWhy,
} from "./pair";
import { readLink, type PairingOffer } from "./pairing";
import {
  allow, inIosTab, keepStorage, kindsOf, pushState, registerWorker, resubscribe, testNotification, turnOff, type PushKinds,
} from "./notify";
import { safeUrl } from "./push";
import {
  Asking, CantAsk, CheckNumbers, NoConnection, NotPairedScreen, PairWait, Paired, PickComputer, SignIn, SignInAgain, SignInFailed,
  SignedOut, type PairingView,
} from "./screens";
import { plugin } from "./shims";
import { SignInError, base64url, deviceName, dropStaleSignIns, finishSignIn, startSignIn, type SignInVia } from "./signin";
import { followTheme } from "./theme";
import { WebApp } from "./WebApp";
import { forgetOutbox } from "../components/phone/outbox";
import type { SettingsModel } from "./WebSettings";
import "../styles/fonts.css";
import "../styles/tokens.css";
import "../styles/components.css";
import "../styles/app.css";
import "../styles/appearance.css";
import "../styles/teams.css";
import "./web.css";
import "./teams/teams.css";
import { TEAMS_ON } from "../lib/teams";
import { webPlace, wsHref } from "./teams/route";
import { startTeams, teamsEvent } from "./teams/store";
import { cloudAnswer, cloudChanged, cloudOwns, cloudReconnected, startCloud } from "./teams/cloud";
import { setAnsweredHere } from "../api";
import { InviteSignedIn, InviteSignedOut } from "./teams/Invite";

// ---- the address first: a pairing link's secret leaves it before anything else runs ----
const path = location.pathname.replace(/\/+$/, "") || "/";
/** HT-137: an invite's token (`/invite#t=<token>`), kept in this tab only while it signs in and joins. */
const INVITE_KEY = "hersir-invite";
let offer: PairingOffer | null = null;
let callback: URLSearchParams | null = null;
if (path === "/invite") {
  // HT-137 (TW31 to TW37): the token leaves the address at once, as a pairing link's secret does; with Teams off, the chat
  const t = new URLSearchParams(location.hash.replace(/^#/, "")).get("t");
  if (t && TEAMS_ON) sessionStorage.setItem(INVITE_KEY, t);
  history.replaceState(null, "", TEAMS_ON && t ? "/#/invite" : "/#/chat");
} else if (path === "/pair") {
  offer = readLink(location.hash);
  history.replaceState(null, "", "/#/chat");
} else if (path === "/callback") {
  callback = new URLSearchParams(location.search);
  history.replaceState(null, "", "/#/chat");
}

markWebApp();
applyAppearance(document.documentElement, getAppearance());
// HT-145: dark or light like the phone, unless Dark or Light was picked; the browser's bars take its page colour
followTheme();
registerWorker();
// a file dropped beside a drop zone doesn't open in the tab instead of the app
window.addEventListener("dragover", (e) => e.preventDefault());
window.addEventListener("drop", (e) => e.preventDefault());
// the web app opens on the chat
if (!location.hash || location.hash === "#" || location.hash === "#/") history.replaceState(null, "", `${location.pathname}${location.search}#/chat`);

const FIXTURE: DeviceFixture | null = typeof __HERSIR_WEB_FIXTURE__ !== "undefined" ? __HERSIR_WEB_FIXTURE__ : null;
/** Hersir Cloud: cloud.hersir.dev, or a test build's (HERSIR_WEB_CLOUD, or its fixture's server). */
const CLOUD: { server: string; socket?: string } = (typeof __HERSIR_WEB_CLOUD__ !== "undefined" && __HERSIR_WEB_CLOUD__)
  || { server: FIXTURE?.server?.replace(/\/+$/, "") || DEFAULT_SERVER, ...(FIXTURE?.socket ? { socket: FIXTURE.socket } : {}) };
/** A pairing link's pairing while the phone signs in first: in localStorage, as the sign-in may come back in another tab
 *  (HT-172); gone once read, or once its pairing ended. */
const PAIR_KEY = "hersir-pair";
/** GA-321's sentence when Hersir Cloud no longer takes this device's token because it was removed on the account page. */
const REMOVED_FROM_CLOUD = "This device was removed from Hersir Cloud on the account page. Sign in to use it again.";
/** GA-400: the computers that were off when notifications were turned off, told when they connect again. */
const PUSH_OFF_LATER = "hersir-push-off-later";
/** HT-150 (C7): how often the phone asks the computer its chat shows, while it sleeps, whether it woke (and when the PWA
 *  shows again). Hersir Cloud tells a phone nothing about its computers' presence. */
const WAKE_EVERY = 30_000;
/** A device token is renewed in its last 30 days (research 3.4). */
const RENEW_BEFORE = 30 * 24 * 60 * 60 * 1000;

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));
const root = createRoot(document.getElementById("root") as HTMLElement);

function stashOffer(o: PairingOffer) {
  try {
    localStorage.setItem(PAIR_KEY, JSON.stringify({ p: o.pairingId, h: o.hostId ?? null, s: base64url(o.secret), until: pairingEnds(o.pairingId) }));
  } catch { /* the browser keeps nothing: the link is scanned again once signed in */ }
}

/** The pairing link that waited for the sign-in, taken out of the storage; none once its pairing ended. `keep`: only drops
 *  one that ended. */
function takeOffer(keep = false): PairingOffer | null {
  try {
    const raw = localStorage.getItem(PAIR_KEY);
    if (!raw) return null;
    const o = JSON.parse(raw) as { p: string; h: string | null; s: string; until?: number };
    const ended = typeof o.until !== "number" || Date.now() > o.until;
    if (!keep || ended) localStorage.removeItem(PAIR_KEY);
    const secret = fromBase64(o.s.replace(/-/g, "+").replace(/_/g, "/"));
    if (keep || ended || !secret || typeof o.p !== "string") return null;
    return { pairingId: o.p, secret, ...(o.h ? { hostId: o.h } : {}) };
  } catch {
    try { localStorage.removeItem(PAIR_KEY); } catch { /* nothing kept */ }
    return null;
  }
}

// ---- the device ----
let device: WebDevice | null = null;
let signInProblem: string | null = null;
/** HT-172: Hersir Cloud refused the sign-in (`/callback?error=…`): its sentence, and the way it started. */
let signInFailed: { problem: string; via: SignInVia } | null = null;
let broken: string | null = null;
if (callback) {
  try {
    // A5: the device whose sign-in ran out signs in again as itself, and keeps its computers
    const kept = await loadDevice().catch(() => null);
    const reg = await finishSignIn(callback, APP_VERSION, kept ?? undefined);
    device = kept && reg.again ? await saveSignedInAgain(kept, reg) : await saveRegistered(reg, CLOUD.socket);
    offer = takeOffer();
  } catch (e) {
    if (e instanceof SignInError && e.via) signInFailed = { problem: e.message, via: e.via };
    else signInProblem = message(e);
  }
} else {
  // sign-ins and a pairing link that waited too long go
  dropStaleSignIns();
  takeOffer(true);
}
if (!device) {
  try {
    device = await loadDevice();
  } catch (e) {
    broken = `This browser's storage can't be used: ${message(e)}`;
  }
}
// a test build's device, on its first start; and again where the stored one can't be read back (Playwright's WebKit on
// Linux stores a CryptoKey in IndexedDB but can't read it)
if (!device && FIXTURE) {
  try {
    device = await installFixture(FIXTURE);
    broken = null;
  } catch (e) {
    broken = `This browser's storage can't be used: ${message(e)}`;
  }
}
// a link opened before signing in (or in again) waits for it in this tab
if (offer && (!device || lapsed(device))) stashOffer(offer);

// ---- the app: the client and the window's commands, once there is a computer ----
type Screen =
  | { kind: "broken"; why: string }
  | { kind: "signin"; problem: string | null }
  | { kind: "again"; problem: string | null }
  | { kind: "failed"; problem: string; via: SignInVia }   // HT-172: Hersir Cloud refused the sign-in
  | { kind: "signedout"; hosts: string[] }
  | { kind: "pair"; note: string | null }   // P1 (HT-148); with a note (removed from a computer), P1 isn't skipped
  | { kind: "pairing"; offer: PairingOffer }
  | { kind: "invite" }
  | { kind: "app" };

let client: Client | null = null;
let selected = "";
let showNote: ((s: string | null) => void) | null = null;
let go: (s: Screen) => void = () => {};
const offlineSince = new Map<string, number>();

/** The hosts as the screens know them (GA-321 P3, P12, P13): one that is connecting shows Connecting… until its session
 *  is up, so a computer that is off shows its offline page (P12), and the band (P13) only one that went offline while its
 *  chat was open. A computer that is off says 3.11's text on its page, not the client's "MacBook is offline." again; the
 *  relay's own reason (it can't be reached) still shows. */
const hostList = (): Host[] => (client?.hosts() ?? []).map((h) => ({
  id: h.id, name: h.name, state: h.state, offlineSince: offlineSince.get(h.id) ?? null, inbox: 0,
  projects: [], message: h.state === "offline" && h.message === offline(h.name) ? null : h.message,
}));

/** HT-150 (C7): a computer that doesn't answer is asleep since Hersir Cloud last saw it, when that is earlier than the
 *  moment this phone found it off (after the phone was offline itself, that is when it came back). */
function lastSeen(d: WebDevice, hostId: string) {
  if (navigator.onLine === false) return;
  computers(d).then((all) => {
    const at = all.find((c) => c.id === hostId)?.lastSeenAt;
    const found = offlineSince.get(hostId);
    if (!at || found === undefined || at >= found) return;
    offlineSince.set(hostId, at);
    void emit("hosts-changed", hostList());
  }).catch(() => {});
}

/** HT-150 (C7): the computer the chat shows sleeps: asked again, quietly (its band stays while it is asked), so a message
 *  that waits for it goes once it is back. Not while the PWA is hidden or the phone offline. */
function wakeCheck(c: Client) {
  if (document.hidden || navigator.onLine === false || !selected) return;
  if (c.hosts().find((h) => h.id === selected)?.state === "offline") c.connect(selected, true).catch(() => {});
}

/** Tries every computer that has no session yet, so the switcher says how each one is, the shown one first. */
function connectAll(c: Client) {
  if (selected) c.connect(selected).catch(() => {});
  for (const h of c.hosts()) {
    if (h.id !== selected && (h.state === "connecting" || h.state === "offline")) c.connect(h.id).catch(() => {});
  }
}

const listened = new Set<string>();
function listen(c: Client, hostId: string) {
  if (listened.has(hostId)) return;
  listened.add(hostId);
  for (const event of WATCH) c.on(hostId, event, (payload) => { if (hostId === selected) void emit(event, payload); });
}

/** Signed out by hand, or this device is no longer on Hersir Cloud: it forgets its keys and its computers, then `next`. */
async function forget(next: Screen) {
  localStorage.removeItem(PUSH_OFF_LATER);
  // HT-150: the chats kept on this phone, and the messages that waited there
  forgetOutbox();
  client?.close();
  client = null;
  await forgetDevice().catch(() => {});
  device = null;
  go(next);
}

/** The device's token ran out or was refused (A5): its session closes and the token goes; its keys and computers stay,
 *  so signing in again brings them back. */
async function ranOut() {
  client?.close();
  client = null;
  if (device) await dropToken(device).catch(() => {});
  go({ kind: "again", problem: null });
}

/** Hersir Cloud refused this device's token (401): removed on the account page, it forgets everything (A1 with GA-321's
 *  sentence); otherwise its sign-in ran out (A5). */
function refused(e: CloudError) {
  void (e.code === "removed" ? forget({ kind: "signin", problem: REMOVED_FROM_CLOUD }) : ranOut());
}

/** A computer removed this phone: it is forgotten, and the chat goes to another one, or pairing when none is left. */
async function removedFrom(hostId: string, name: string) {
  if (!device) return;
  await forgetHost(hostId).catch(() => {});
  forgetOutbox(hostId);
  device.hosts = device.hosts.filter((h) => h.hostId !== hostId);
  client?.dropHost(hostId, removed(name));
  listened.delete(hostId);
  const note = removed(name);
  if (device.hosts.length === 0) { go({ kind: "pair", note }); return; }
  void emit("hosts-changed", hostList());
  if (selected === hostId) void select(device.hosts[0].hostId);
  showNote?.(note);
}

/** Forgets the computers Hersir Cloud no longer pairs this phone with (`GET /pairs`); signs in again when its token no
 *  longer works. */
async function checkPairs() {
  const d = device;
  if (!d) return;
  try {
    const paired = await pairedHosts(d);
    for (const h of [...d.hosts]) if (!paired.has(h.hostId)) await removedFrom(h.hostId, h.name);
  } catch (e) {
    if (signedOut(e)) refused(e);
  }
}

// ---- notifications on each computer (GA-400) ----

/** Whether this phone gets notifications: read at the start, set by Allow and Turn off. */
let pushOn: Promise<boolean> = pushState().then((st) => st === "on", () => false);

const offLater = (): string[] => { try { return JSON.parse(localStorage.getItem(PUSH_OFF_LATER) ?? "[]") as string[]; } catch { return []; } };
const setOffLater = (ids: string[]) => {
  if (ids.length) localStorage.setItem(PUSH_OFF_LATER, JSON.stringify([...new Set(ids)]));
  else localStorage.removeItem(PUSH_OFF_LATER);
};

/** `remote_push_set` on every computer that is connected now; a sentence for each that refused. The others are told when
 *  they connect (`pushOnConnect`). */
async function pushOnComputers(on: boolean): Promise<string[]> {
  pushOn = Promise.resolve(on);
  const c = client;
  if (!c) return [];
  const up = c.hosts().filter((h) => h.state === "connected");
  const failed: string[] = [];
  await Promise.all(up.map((h) => c.call(h.id, "remote_push_set", { on }).catch((e) => { failed.push(`${h.name}: ${message(e)}`); })));
  // those not told now: off when they come back
  setOffLater(on ? [] : c.hosts().filter((h) => !up.includes(h)).map((h) => h.id));
  return failed;
}

/** A computer's session just came up: it is told the phone wants notifications, or, if it missed being told it no longer
 *  does, that. Quietly: a computer whose Hersir has no pushes yet refuses the command. */
function pushOnConnect(c: Client, hostId: string) {
  void pushOn.then((on) => {
    const later = offLater();
    if (!on && !later.includes(hostId)) return;
    c.call(hostId, "remote_push_set", { on }).then(() => { if (!on) setOffLater(offLater().filter((id) => id !== hostId)); }, () => {});
  });
}

/** HT-154 (N1): the switches per kind a computer has for this phone; with `set`, those it names change there first. A
 *  computer that can't be reached, or whose Hersir is older, refuses with its sentence. */
async function pushKinds(hostId: string, set?: Partial<PushKinds>): Promise<PushKinds> {
  const c = client;
  if (!c) throw new Error("Pair with a computer first.");
  return kindsOf(await c.call(hostId, "remote_push_kinds", set ? { kinds: set } : {}));
}

/** Sign out, from Settings' S2: notifications off first (where it can), then everything goes, and A6 names the computers
 *  this phone forgot. */
async function signOutByHand(d: WebDevice) {
  const hosts = d.hosts.map((h) => h.name);
  if ((await pushState().catch(() => "off")) === "on") await turnOff(d, pushOnComputers).catch(() => {});
  await forget({ kind: "signedout", hosts });
}

// a tap on a notification while the PWA is open (sw.ts): that computer, and its chat
navigator.serviceWorker?.addEventListener("message", (e: MessageEvent) => {
  const m = e.data as { type?: unknown; host?: unknown; url?: unknown } | null;
  if (m?.type !== "hersir-open" || !client || !device) return;
  const host = typeof m.host === "string" ? m.host.toLowerCase() : null;
  if (host && host !== selected && device.hosts.some((h) => h.hostId === host)) void select(host).catch(() => {});
  location.hash = safeUrl(typeof m.url === "string" ? m.url : null);
});
navigator.serviceWorker?.startMessages();

function startApp(d: WebDevice): Client {
  if (client) return client;
  const c = new Client(d);
  client = c;
  const asked = new URLSearchParams(location.search).get(HOST_PARAM)?.toLowerCase();
  selected = d.hosts.find((h) => h.hostId === asked)?.hostId ?? d.hosts[0]?.hostId ?? "";
  const uploadAll = async (files: File[]): Promise<string[]> => {
    const paths: string[] = [];
    const failed: string[] = [];
    for (const f of files) {
      try { paths.push(await c.upload(selected, f)); } catch (e) { failed.push(`${f.name}: ${message(e)}`); }
    }
    if (failed.length) showNote?.(`Not added: ${failed.join("; ")}`);
    return paths;
  };
  setFileUploader(uploadAll);
  const fileOf = async (answer: unknown): Promise<Blob> => c.blob(selected, answer as BlobAnswer);

  mockWindows("main");
  mockIPC(async (cmd, args) => {
    const a = (args ?? {}) as Record<string, unknown>;
    if (cmd.startsWith("plugin:")) return plugin(cmd, a, uploadAll);
    switch (cmd) {
      // the window's own commands: the computer the chip shows
      case "hosts": return hostList();
      case "host_select": {
        const id = String(a.hostId ?? "").toLowerCase();
        if (!d.hosts.some((h) => h.hostId === id)) throw new Error("This phone isn't paired with that computer.");
        selected = id;
        c.connect(id).catch(() => {});
        return null;
      }
      case "host_notify_when_back": return null;
      case "host_check_again": {
        const id = String(a.hostId ?? selected).toLowerCase();
        await c.connect(id).catch(() => {});
        return hostList().find((h) => h.id === id) ?? null;
      }
      // the offline page asks for this computer's own Hersir Cloud: the phone's plan is its computers'
      case "remote_status": return { on: false, keepAwake: false, signedIn: true, plan: true, devices: [], problem: null };
      // a computer's file: downloaded in the browser
      case "open_file": {
        const answer = await c.call(selected, cmd, a) as BlobAnswer;
        const url = URL.createObjectURL(await fileOf(answer));
        const link = Object.assign(document.createElement("a"), { href: url, download: answer.name ?? "file" });
        link.click();
        setTimeout(() => URL.revokeObjectURL(url), 60_000);
        return null;
      }
      case "screenshot_bytes": return (await fileOf(await c.call(selected, cmd, a))).arrayBuffer();
      // HT-138: while a workspace's board or card shows, Hersir Cloud's rows answer their reads and refuse their writes
      // (teams/cloud.ts); the rest still goes to the computer
      default: return cloudAnswer(cmd, a) ?? c.call(selected, cmd, a);
    }
  }, { shouldMockEvents: true });
  setAnsweredHere(cloudOwns);
  for (const h of d.hosts) listen(c, h.hostId);
  const up = new Set<string>();
  c.onChange(() => {
    for (const h of c.hosts()) {
      if (h.state === "connected") { if (!up.has(h.id)) { up.add(h.id); pushOnConnect(c, h.id); } } else up.delete(h.id);
      if (h.state === "offline") { if (!offlineSince.has(h.id)) { offlineSince.set(h.id, Date.now()); lastSeen(d, h.id); } } else offlineSince.delete(h.id);
      if (h.state === "removed") void removedFrom(h.id, h.name);
    }
    void emit("hosts-changed", hostList());
  });
  c.onRefused = (hostId, e) => {
    if (e.status === 401) { refused(e); return; }
    if (e.status !== 403 || !hostId) return;
    // a computer that removed this phone: Hersir Cloud has no pair for them any more
    void checkPairs();
  };
  // HT-137: the workspaces (Teams), and their channels' events
  startTeams(d, {
    onRemoved: (name) => showNote?.(`You were removed from ${name}.`),
    watch: (id) => c.watch(`private-workspace.${id}`),
  });
  c.onChannel = (channel, event, data) => {
    if (!channel.startsWith("private-workspace.")) return;
    const ws = channel.slice("private-workspace.".length);
    teamsEvent(event, data, ws);
    // HT-138: a shared project changed; the board catches up
    if (event === "ws.changed") cloudChanged(ws, data);
  };
  // HT-138: the shared boards on app.hersir.dev, kept current from each workspace's feed: on the ring, every 30 seconds
  // while Reverb can't be reached, and once at each reconnect
  startCloud({ device: d, relayUp: () => c.relayUp(), relay: () => c.relay() });
  c.onRelay = (up) => { if (up) cloudReconnected(); };
  if (TEAMS_ON) c.relay();
  // a computer removed this phone (or the account page did): `device.removed` on the account's channel
  c.onAccount = (event, data) => {
    teamsEvent(event, data);
    const id = (data as { id?: unknown } | null)?.id;
    if (event === "device.removed" && typeof id === "string" && device && id.toLowerCase() === device.deviceId) void checkPairs();
  };
  // sessions from the start: the chat's first reads find one, and the switcher knows how each computer is
  connectAll(c);
  // HT-150: a computer asleep is asked again now and then, and when the PWA shows again
  setInterval(() => { if (client === c) wakeCheck(c); }, WAKE_EVERY);
  document.addEventListener("visibilitychange", () => { if (client === c) wakeCheck(c); });
  window.addEventListener("pagehide", () => c.close());
  return c;
}

/** A computer just paired: the client gets it, and the chat shows it. */
function added(d: WebDevice, host: WebHost) {
  d.hosts = [...d.hosts.filter((h) => h.hostId !== host.hostId), host];
  if (!client) { startApp(d); return; }
  client.addHost(host);
  client.connect(host.hostId).catch(() => {});
  listen(client, host.hostId);
  void emit("hosts-changed", hostList());
}

/** Renews the device's token in its last 30 days (`POST /devices/me/token`). */
async function renew(d: WebDevice) {
  if (!d.expiresAt || d.expiresAt - Date.now() > RENEW_BEFORE) return;
  try {
    const r = await cloud(d, "POST", "/devices/me/token", {}) as { device_token?: unknown; expires_at?: unknown };
    if (typeof r?.device_token !== "string") return;
    d.token = r.device_token;
    d.expiresAt = typeof r.expires_at === "number" ? r.expires_at : 0;
    await saveToken(d);
  } catch (e) {
    if (signedOut(e)) refused(e);
  }
}

// ---- the screens ----

/** The link's pairing: joins it, waits for the computer's Add, and keeps it; then P3. */
function Pairing({ d, offer: o, back }: { d: WebDevice; offer: PairingOffer; back: () => void }) {
  const [host, setHost] = useState<{ hostId: string | null; name: string } | null>(null);
  const [view, setView] = useState<PairingView>({ kind: "waiting", until: pairingEnds(o.pairingId) });
  const [abort] = useState(() => new AbortController());
  const [kept, setKept] = useState<WebHost | null>(null);
  useEffect(() => {
    let live = true;
    (async () => {
      const who = await whoShowed(d, o);
      if (!live) return;
      setHost(who);
      try {
        // the phone's name is made from the browser (HT-148: it isn't asked here; Devices changes it)
        const h = await pair(d, o, d.name ?? deviceName(), who, APP_VERSION, abort.signal);
        if (!live) return;
        setHost({ hostId: h.hostId, name: h.name });
        setKept(h);
        added(d, h);
        // the device's keys and its computers stay, where the browser grants it (research 3.14)
        keepStorage();
        setView({ kind: "paired" });
      } catch (e) {
        if (!live || e instanceof Cancelled) return;
        if (signedOut(e)) { refused(e); return; }
        setView({ kind: "refused", message: message(e) });
      }
    })();
    return () => { live = false; };
    // the pairing runs once
  }, []);
  return createElement(PairWait, {
    host: host?.name ?? "…", view,
    onCancel: () => { abort.abort(); back(); },
    onOpen: () => openChat(kept),
  });
}

/** P3's Open the chat: the chat of the computer that just paired. */
function openChat(kept: WebHost | null) {
  go({ kind: "app" });
  if (kept) void select(kept.hostId).catch(() => {});
  location.hash = "#/chat";
}

type Step =
  | { kind: "pick"; problem: string | null }
  | { kind: "asking"; c: Computer; asked: Asked | null }
  | { kind: "paired"; host: WebHost }
  | { kind: "failed"; c: Computer; why: NotPairedWhy }
  | { kind: "cant"; c: Computer };

/** HT-148, pairing by picking a computer (design/pwa-2/README.md, *Sign-in and pairing, as one flow*): P1 lists the
 *  account's computers this phone isn't paired with, and is skipped with one (`auto`); picking one asks it (P2, with the
 *  two numbers it shows too); Add there is P3, Not this phone P4, no answer in 2 minutes P5, a computer that isn't online
 *  P6, each with Ask PC again and, with another computer, Pick another computer. HT-172: a Hersir Cloud that can't take
 *  the request yet says to scan the computer's QR code, with Back to the list. `back`: P1's Back, with a computer paired
 *  already. */
function PairByPicking({ d, note, auto, back }: { d: WebDevice; note: string | null; auto: boolean; back?: () => void }) {
  const [list, setList] = useState<Computer[] | null>(null);
  const [step, setStep] = useState<Step>({ kind: "pick", problem: null });
  const [abort, setAbort] = useState<AbortController | null>(null);
  const [skipped, setSkipped] = useState(false);
  /** The account has computers, and this phone is paired with each. */
  const [allPaired, setAllPaired] = useState(false);
  useEffect(() => () => abort?.abort(), [abort]);

  const ask = (c: Computer) => {
    const a = new AbortController();
    setAbort(a);
    setStep({ kind: "asking", c, asked: null });
    askComputer(d, c, APP_VERSION, a.signal, (asked) => { if (!a.signal.aborted) setStep({ kind: "asking", c, asked }); })
      .then((h) => {
        if (a.signal.aborted) return;
        added(d, h);
        keepStorage();
        setStep({ kind: "paired", host: h });
      })
      .catch((e) => {
        if (a.signal.aborted || e instanceof Cancelled) return;
        if (signedOut(e)) { refused(e); return; }
        if (e instanceof NotPaired) { setStep({ kind: "failed", c, why: e.why }); return; }
        if (e instanceof CantAskYet) { setStep({ kind: "cant", c }); return; }
        setStep({ kind: "pick", problem: message(e) });
      });
  };

  // the list, each time P1 shows (a computer may have woken meanwhile); with one, P1 is skipped once
  useEffect(() => {
    if (step.kind !== "pick") return;
    let live = true;
    computers(d).then((all) => {
      if (!live) return;
      const mine = new Set(d.hosts.map((h) => h.hostId));
      const open = all.filter((c) => !mine.has(c.id));
      setList(open);
      setAllPaired(all.length > 0 && open.length === 0);
      if (auto && !skipped && open.length === 1) { setSkipped(true); ask(open[0]); }
    }).catch((e) => {
      if (!live) return;
      if (signedOut(e)) { refused(e); return; }
      setList([]);
      setStep({ kind: "pick", problem: message(e) });
    });
    return () => { live = false; };
    // read again when P1 shows again
  }, [step.kind]);

  const toPick = () => { abort?.abort(); setStep({ kind: "pick", problem: null }); };
  const others = (list?.length ?? 0) > 1;
  switch (step.kind) {
    case "pick":
      return createElement(PickComputer, {
        computers: list, account: d.account?.email ?? null, note, problem: step.problem, onBack: back, allPaired,
        onPick: (id: string) => { const c = list?.find((x) => x.id === id); if (c) ask(c); },
      });
    case "asking": {
      // Cancel: back to P1 (to where P1 was skipped from, when there is somewhere to go back to)
      const cancel = () => { if (skipped && !others && back) { abort?.abort(); back(); } else toPick(); };
      if (!step.asked) return createElement(Asking, { host: step.c.name, onCancel: cancel });
      return createElement(CheckNumbers, { host: step.c.name, numbers: step.asked.numbers, until: step.asked.expiresAt, onCancel: cancel });
    }
    case "paired":
      return createElement(Paired, { host: step.host.name, onOpen: () => openChat(step.host) });
    case "failed": {
      const c = step.c;
      return createElement(NotPairedScreen, {
        host: c.name, why: step.why, lastSeenAt: c.lastSeenAt, onAgain: () => ask(c), onOther: others ? toPick : undefined,
      });
    }
    case "cant":
      return createElement(CantAsk, { host: step.c.name, onBack: toPick });
  }
}

/** HT-137: an invite waits in this tab to be joined. */
const inviteToken = (): string | null => (TEAMS_ON ? sessionStorage.getItem(INVITE_KEY) : null);

/** HT-137: the account's pages and a workspace's work without a computer. */
const placeWithoutComputer = (): boolean => {
  const p = webPlace(location.hash);
  return p?.kind === "account" || (TEAMS_ON && p?.kind === "ws");
};

/** Goes on at once, once drawn. */
function Wait({ go: on }: { go: () => void }) {
  useEffect(() => { on(); }, []);
  return null;
}

function first(): Screen {
  if (broken) return { kind: "broken", why: broken };
  // HT-172: a refused sign-in shows its sentence and the way it started, for a new phone and one signing in again
  if (signInFailed && (!device || lapsed(device))) return { kind: "failed", ...signInFailed };
  if (!device) return inviteToken() && !signInProblem ? { kind: "invite" } : { kind: "signin", problem: signInProblem };
  if (lapsed(device)) return { kind: "again", problem: signInProblem };
  if (offer) return { kind: "pairing", offer };
  if (inviteToken()) return { kind: "invite" };
  if (device.hosts.length === 0 && !placeWithoutComputer()) return { kind: "pair", note: null };
  return { kind: "app" };
}

function Pwa() {
  const [screen, setScreen] = useState<Screen>(first);
  const [note, setNote] = useState<string | null>(null);
  const [online, setOnline] = useState(() => navigator.onLine !== false);
  useEffect(() => { go = setScreen; showNote = setNote; return () => { showNote = null; }; }, []);
  useEffect(() => {
    // back online: the computers are tried again at once (S8)
    const on = () => { setOnline(true); if (client) connectAll(client); };
    const off = () => setOnline(false);
    window.addEventListener("online", on);
    window.addEventListener("offline", off);
    return () => { window.removeEventListener("online", on); window.removeEventListener("offline", off); };
  }, []);
  useEffect(() => { if (device && !lapsed(device)) { void renew(device); void resubscribe(device); } }, []);
  const d = device;
  const toPair = () => setScreen({ kind: "pair", note: null });
  const settings = useMemo<SettingsModel | null>(() => d && {
    phone: d.name ?? deviceName(),
    account: d.account?.email ?? null,
    pushState,
    allow: () => allow(d, pushOnComputers),
    turnOff: () => turnOff(d, pushOnComputers),
    test: testNotification,
    kinds: pushKinds,
    pair: toPair,
    signOut: () => signOutByHand(d),
  }, [d]);
  const home = () => setScreen(d && d.hosts.length > 0 ? { kind: "app" } : { kind: "pair", note: null });
  const signIn = (via: SignInVia) => startSignIn(CLOUD.server, undefined, via);
  switch (screen.kind) {
    case "broken":
      return createElement("div", { className: "web-empty" }, createElement("h1", null, "Hersir"), createElement("p", null, screen.why));
    case "signin":
      return createElement(SignIn, { problem: screen.problem, onSignIn: signIn, install: inIosTab() });
    case "again":
      return createElement(SignInAgain, {
        problem: screen.problem, onSignIn: signIn, hosts: d?.hosts.map((h) => h.name) ?? [], account: d?.account?.email || null,
      });
    case "signedout":
      return createElement(SignedOut, { hosts: screen.hosts, onSignIn: signIn });
    case "failed":
      return createElement(SignInFailed, { problem: screen.problem, via: screen.via, onSignIn: signIn });
    case "pair":
      if (!d) return null;
      if (!online) return createElement(NoConnection, { hosts: [], onRetry: () => setOnline(navigator.onLine !== false) });
      return createElement(PairByPicking, {
        d, note: screen.note, auto: !screen.note,
        back: d.hosts.length > 0 ? () => setScreen({ kind: "app" }) : undefined,
      });
    case "invite": {
      const token = inviteToken();
      const done = () => sessionStorage.removeItem(INVITE_KEY);
      if (!d) return createElement(InviteSignedOut, { onSignIn: signIn });
      if (!token) { location.hash = "#/chat"; return createElement(Wait, { go: home }); }
      return createElement(InviteSignedIn, {
        d, token, onSignIn: signIn,
        onOpen: (w: { id: string }) => { done(); location.hash = wsHref(w.id); setScreen({ kind: "app" }); },
        onHome: () => { done(); location.hash = "#/chat"; home(); },
      });
    }
    case "pairing":
      if (!d) return null;
      return createElement(Pairing, { key: screen.offer.pairingId, d, offer: screen.offer, back: home });
    case "app": {
      if (!d) return null;
      const c = startApp(d);
      return createElement(WebApp, {
        retry: () => { connectAll(c); return (selected ? c.connect(selected) : Promise.resolve()).finally(() => setOnline(navigator.onLine !== false)); },
        note, closeNote: () => setNote(null), online, onPair: toPair, settings, device: d,
      });
    }
  }
}

root.render(createElement(Pwa));
