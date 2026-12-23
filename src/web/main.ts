// The PWA (GA-396, GA-397; research 3.13, 3.14 and 5.8): the Chief's chat at app.hersir.dev, worked by your computers over
// end-to-end encrypted sessions. `npm run build:web` builds it from web.html, which starts here, into static files
// (dist-web).
//
// Where it starts (GA-397):
// - `/callback?code=…&state=…`: back from Hersir Cloud's sign-in (signin.ts): the code is traded, this device registered
//   and stored, and the address is `/` again at once;
// - `/pair#…`: a computer's QR link from before HT-178: the part after `#` leaves the address before anything else and is
//   never read; the app opens and says pairing isn't needed any more (`PAIRING_GONE`);
// - then: not signed in → A1; the sign-in ran out → A5; else the chat of the computer the chip shows.
//
// HT-178, signed in means connected: every computer signed in to the same Hersir Cloud account is there, with no pairing.
// The account's computers come from `GET /devices` (pair.ts `computers`): at each start (what was kept shows at once, so a
// reload, a tab opened again or a browser started again is connected before the list is back), on `device.added`,
// `device.removed` and the account's other `device.` events, every 5 minutes, when the app shows again, when Switch
// computer opens and on Check again. A session starts with each one that is online with Use from other devices on, with
// the keys the list has; one asleep shows since when it was last seen, and is asked again when it wakes; one signed out
// or removed says so in the list. The list and the sessions read the same source, so a computer listed as on is never
// refused as not signed in. With no computer on the account: one sentence (`NO_COMPUTER`), and no button.
//
// HT-147: a token that ran out or that Hersir Cloud refused (401 `signed_out`) costs nothing: the device keeps its keys
// and shows A5, and signing in again registers the same device (signin.ts, `Kept`). Only Sign out forgets it (Settings'
// S2, then A6), as a device removed on the account page (401 `removed`) does (A1 with GA-321's sentence).
//
// GA-400: the service worker (sw.ts: the app shell offline, and the computers' sealed pushes) is registered first.
// HT-154: Safari on an iPhone outside the Home Screen says so on A1, which opens I1 (Add to Home Screen) before anything
// is stored; nothing shows before the chat. HT-172: there, adding to the Home
// Screen is A1's first step, and signing in the second choice. A sign-in Hersir Cloud refused (`/callback?error=…`)
// shows its sentence and the one way it started (SignInFailed), not A1 again. HT-173: so does a sign-in that comes back
// to no sign-in on its way in this browser, or one that never came back within 30 minutes (signin.ts, STALE).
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
import { markWebApp, setFileUploader, setWebDevice } from "../lib/webApp";
import type { Host } from "../types";
import { APP_VERSION, Client, NOT_LISTED, WATCH, offline, type BlobAnswer } from "./client";
import {
  DEFAULT_SERVER, dropToken, forgetDevice, installFixture, lapsed, loadDevice, saveHost, saveHosts, saveRegistered, saveSignedInAgain, saveToken,
  type DeviceFixture, type WebDevice,
} from "./device";
import type { CloudError } from "./errors";
import { PAIRING_GONE, cloud, computers, directoryProjects, hostOf, signedOut, type Computer } from "./pair";
import {
  allow, inIosTab, keepStorage, kindsOf, pushState, registerWorker, resubscribe, testNotification, turnOff, type PushKinds,
} from "./notify";
import { safeUrl } from "./push";
import { Looking, NoComputer, NoConnection, SignIn, SignInAgain, SignInFailed, SignedOut } from "./screens";
import { plugin } from "./shims";
import { STALE, SignInError, deviceName, dropStaleSignIns, finishSignIn, startSignIn, type SignInVia } from "./signin";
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
import { stripeReturn, webPlace, wsHref } from "./teams/route";
import { startTeams, teamsEvent } from "./teams/store";
import { cloudAnswer, cloudChanged, cloudClaimChanged, cloudOwns, cloudReconnected, startCloud } from "./teams/cloud";
import { setAnsweredHere } from "../api";
import { InviteSignedIn, InviteSignedOut } from "./teams/Invite";

// ---- the address first: an old pairing link's secret leaves it before anything else runs ----
const path = location.pathname.replace(/\/+$/, "") || "/";
/** HT-137: an invite's token (`/invite#t=<token>`), kept in this tab only while it signs in and joins. */
const INVITE_KEY = "hersir-invite";
let callback: URLSearchParams | null = null;
/** HT-178: an old pairing link (`/pair#…`) opened the app: it says pairing isn't needed any more. */
let oldPairLink = false;
/** HT-186: back from Stripe (Checkout or the portal): the page the person left for it. */
const fromStripe = stripeReturn(path, location.search, TEAMS_ON);
if (path === "/invite") {
  // HT-137 (TW31 to TW37): the token leaves the address at once; with Teams off, the chat
  const t = new URLSearchParams(location.hash.replace(/^#/, "")).get("t");
  if (t && TEAMS_ON) sessionStorage.setItem(INVITE_KEY, t);
  history.replaceState(null, "", TEAMS_ON && t ? "/#/invite" : "/#/chat");
} else if (path === "/pair") {
  // its part after `#` is never read, and leaves the address before anything else
  oldPairLink = true;
  history.replaceState(null, "", "/#/chat");
} else if (path === "/callback") {
  callback = new URLSearchParams(location.search);
  history.replaceState(null, "", "/#/chat");
} else if (fromStripe) {
  history.replaceState(null, "", `/${fromStripe}`);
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
/** GA-321's sentence when Hersir Cloud no longer takes this device's token because it was removed on the account page. */
const REMOVED_FROM_CLOUD = "This device was removed from Hersir Cloud on the account page. Sign in to use it again.";
/** GA-400: the computers that were off when notifications were turned off, told when they connect again. */
const PUSH_OFF_LATER = "hersir-push-off-later";
/** HT-178: the computer picked last in this browser, so a new tab or the browser started again opens it: nothing to pick
 *  again. */
const LAST_COMPUTER = "hersir-last-computer";
/** HT-150 (C7): how often the phone asks the computer its chat shows, while it sleeps, whether it woke (and when the PWA
 *  shows again). */
const WAKE_EVERY = 30_000;
/** HT-178: how often the account's computers are read again, besides their `device.` events (as the desktop does). */
const READ_EVERY = 5 * 60_000;
/** HT-178: with no computer on the account yet, how often it is asked whether one signed in (its `device.added` may be
 *  lost). */
const NONE_EVERY = 15_000;
/** A device token is renewed in its last 30 days (research 3.4). */
const RENEW_BEFORE = 30 * 24 * 60 * 60 * 1000;

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));
const root = createRoot(document.getElementById("root") as HTMLElement);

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
  } catch (e) {
    if (e instanceof SignInError && e.via) signInFailed = { problem: e.message, via: e.via };
    else signInProblem = message(e);
  }
} else {
  // sign-ins on their way that waited too long go (HT-172); HT-173: one that never came back here says so, with the way
  // it started, instead of A1 with nothing said
  const stale = dropStaleSignIns();
  if (stale) signInFailed = { problem: STALE, via: stale };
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
// HT-178: signed in, the browser is asked to keep this site's storage: the device's keys are its sign-in (research 3.14)
if (device && !lapsed(device)) keepStorage();

// ---- the app: the client and the window's commands, once signed in ----
type Screen =
  | { kind: "broken"; why: string }
  | { kind: "signin"; problem: string | null }
  | { kind: "again"; problem: string | null }
  | { kind: "failed"; problem: string; via: SignInVia }   // HT-172: Hersir Cloud refused the sign-in
  | { kind: "signedout"; hosts: string[] }
  | { kind: "looking"; problem: string | null }   // HT-178: the account's computers, read the first time
  | { kind: "none" }   // HT-178: no computer on the account yet
  | { kind: "invite" }
  | { kind: "app" };

let client: Client | null = null;
let selected = "";
let showNote: ((s: string | null) => void) | null = null;
let shown: Screen["kind"] = "signin";
let setScreenTo: (s: Screen) => void = () => {};
const go = (s: Screen) => { shown = s.kind; setScreenTo(s); };
const offlineSince = new Map<string, number>();
/** The computers this page had a session with: one of them that goes is asleep since this page found it off. */
const everUp = new Set<string>();

/** The hosts as the screens know them (GA-321 P3, P12, P13), in the account's order, each with its projects as it last
 *  told them (HT-178): one that is connecting shows Connecting… until its session is up, so a computer that is off shows
 *  its offline page (P12), and the band (P13) only one that went offline while its chat was open. A computer that is off
 *  says 3.11's text on its page, not the client's "MacBook is offline." again; the relay's own reason (it can't be
 *  reached) still shows. */
const hostList = (): Host[] => {
  const d = device;
  const live = new Map((client?.hosts() ?? []).map((h) => [h.id, h]));
  return (d?.hosts ?? []).flatMap((w) => {
    const h = live.get(w.hostId);
    if (!h) return [];
    return [{
      id: h.id, name: h.name, state: h.state, offlineSince: offlineSince.get(h.id) ?? null, inbox: 0, projects: w.projects ?? [],
      message: h.state === "offline" && h.message === offline(h.name) ? null : h.message,
    }];
  });
};

/** HT-150 (C7), HT-178: since when a computer that doesn't answer is asleep: when this page found it off, for one it had a
 *  session with; else when Hersir Cloud last saw it. */
function noteOffline(hostId: string) {
  if (offlineSince.has(hostId)) return;
  const seen = device?.hosts.find((h) => h.hostId === hostId)?.lastSeenAt;
  offlineSince.set(hostId, !everUp.has(hostId) && seen && seen < Date.now() ? seen : Date.now());
}

/** HT-150 (C7): the computer the chat shows sleeps: asked again, quietly (its band stays while it is asked), so a message
 *  that waits for it goes once it is back. Not while the PWA is hidden or the phone offline. */
function wakeCheck(c: Client) {
  if (document.hidden || navigator.onLine === false || !selected) return;
  if (c.hosts().find((h) => h.id === selected)?.state === "offline") c.connect(selected, true).catch(() => {});
}

/** HT-178: a session with every computer of the account that isn't signed out, the shown one first; one the account has
 *  asleep is asked quietly (it may have woken since), and one with Use from other devices off isn't asked. `all`: also the
 *  computers asleep that aren't shown, and those that ended a session themselves (at the start, Try again, back online). */
function connectAll(c: Client, all = true) {
  const d = device;
  if (!d) return;
  const order = [...d.hosts].sort((a, b) => Number(b.hostId === selected) - Number(a.hostId === selected));
  for (const h of order) {
    const live = c.hosts().find((x) => x.id === h.hostId);
    if (!live || live.state === "connected" || live.state === "signed_out" || live.state === "remote_off") continue;
    // a computer that ended the session itself (an older Hersir) is asked again only when asked to (Try again, back online)
    if (!all && (live.state === "old_version" || live.state === "removed")) continue;
    if (live.state === "offline" && !all && h.hostId !== selected && h.online !== true) continue;
    c.connect(h.hostId, true).catch(() => {});
  }
}

const listened = new Set<string>();
function listen(c: Client, hostId: string) {
  if (listened.has(hostId)) return;
  listened.add(hostId);
  for (const event of WATCH) {
    c.on(hostId, event, (payload) => {
      if (hostId === selected) void emit(event, payload);
      // HT-178: its projects changed: read again, for the lists that show every computer's
      if (event === "rows-changed" && (payload as { table?: unknown } | null)?.table === "projects") readDirectory(c, hostId);
    });
  }
}

/** HT-178: a computer's projects as it tells them (`remote_directory`), kept with it, so they show beside the other
 *  computers' and on its page while it is asleep. An older Hersir that doesn't answer it keeps what was there. */
function readDirectory(c: Client, hostId: string) {
  c.call(hostId, "remote_directory", {}).then((answer) => {
    const projects = directoryProjects(answer);
    const h = device?.hosts.find((x) => x.hostId === hostId);
    if (!projects || !h || client !== c) return;
    if (JSON.stringify(h.projects ?? null) === JSON.stringify(projects)) return;
    h.projects = projects;
    void saveHost(h).catch(() => {});
    void emit("hosts-changed", hostList());
  }, () => { /* an older Hersir, or it went */ });
}

/** Signed out by hand, or this device is no longer on Hersir Cloud: it forgets its keys and its computers, then `next`. */
async function forget(next: Screen) {
  localStorage.removeItem(PUSH_OFF_LATER);
  localStorage.removeItem(LAST_COMPUTER);
  // HT-150: the chats kept on this phone, and the messages that waited there
  forgetOutbox();
  client?.close();
  client = null;
  await forgetDevice().catch(() => {});
  device = null;
  go(next);
}

/** The device's token ran out or was refused (A5): its session closes and the token goes; its keys stay, so signing in
 *  again brings the account's computers back. */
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

// ---- HT-178: the account's computers ----

/** The first computer to show: the one the address names when the account has it, else the one picked last in this
 *  browser (HT-178) while it isn't signed out, else the first in the account's order (online first). */
function startHost(d: WebDevice): string {
  const asked = new URLSearchParams(location.search).get(HOST_PARAM)?.toLowerCase();
  const last = localStorage.getItem(LAST_COMPUTER);
  return d.hosts.find((h) => h.hostId === asked)?.hostId ?? d.hosts.find((h) => h.hostId === last && !h.signedOut)?.hostId
    ?? d.hosts[0]?.hostId ?? "";
}

/** HT-178: the window starts on the computer this page starts on: lib/hosts reads it from the address (?hersir.host). */
function startOn(id: string) {
  const q = new URLSearchParams(location.search);
  if (!id || q.get(HOST_PARAM)) return;
  q.set(HOST_PARAM, id);
  history.replaceState(history.state, "", `${location.pathname}?${q}${location.hash}`);
}

let reading: Promise<void> | null = null;
let readAgain = false;
let lastRead = 0;
/** Reads the account's computers again (`readOnce`); a read asked for while one is on its way runs once more after it. */
function readComputers(): Promise<void> {
  if (reading) { readAgain = true; return reading; }
  reading = (async () => {
    do { readAgain = false; await readOnce(); } while (readAgain);
  })().finally(() => { reading = null; });
  return reading;
}

let soonTimer: ReturnType<typeof setTimeout> | null = null;
/** An event on the account's channel: the computers are read again in a moment (several events, one read). */
function readSoon() {
  if (soonTimer) return;
  soonTimer = setTimeout(() => { soonTimer = null; void readComputers(); }, 250);
}

/** The account's computers as Hersir Cloud lists them now: kept on this device, given to the sessions (a new one starts,
 *  one that left ends), and those online connected. The chat goes to another computer when the shown one left the
 *  account; with none left, the one sentence shows; with one there again, the chat. A token Hersir Cloud refuses signs in
 *  again (A5), or forgets the device when it was removed. */
async function readOnce() {
  const d = device;
  if (!d || lapsed(d)) return;
  let list: Computer[];
  try {
    list = await computers(d);
  } catch (e) {
    if (signedOut(e)) { refused(e); return; }
    // Hersir Cloud can't be reached: what was kept stays; the first look says why
    if (shown === "looking") go({ kind: "looking", problem: message(e) });
    return;
  }
  if (device !== d) return;
  lastRead = Date.now();
  const known = new Map(d.hosts.map((h) => [h.hostId, h]));
  d.hosts = list.map((x) => hostOf(x, known.get(x.id)));
  void saveHosts(d.hosts).catch(() => {});
  const c = startClient(d);
  c.sync(d.hosts);
  for (const h of d.hosts) {
    listen(c, h.hostId);
    // one asleep that this page never reached: since Hersir Cloud last saw it
    if (!everUp.has(h.hostId) && h.online === false && !h.signedOut) offlineSince.set(h.hostId, h.lastSeenAt ?? Date.now());
  }
  // a computer that left: its listeners went with its session, and come again if it is back
  for (const id of [...listened]) if (!d.hosts.some((h) => h.hostId === id)) listened.delete(id);
  const before = selected;
  if (!d.hosts.some((h) => h.hostId === selected)) { selected = startHost(d); startOn(selected); }
  connectAll(c, false);
  void emit("hosts-changed", hostList());
  // the shown computer left the account: the chat shows another one
  if (before && selected && before !== selected) void select(selected).catch(() => {});
  if (d.hosts.length === 0 && !placeWithoutComputer() && (shown === "app" || shown === "looking")) go({ kind: "none" });
  else if (d.hosts.length > 0 && (shown === "none" || shown === "looking")) go({ kind: "app" });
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
  if (!c) throw new Error("Sign in to Hersir on a computer with the same account first.");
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

/** The client and the window's commands, once signed in (HT-178: also before any computer is there, so the account's
 *  `device.added` comes); what was kept is connected at once, and the account's computers are read. */
function startClient(d: WebDevice): Client {
  if (client) return client;
  const c = new Client(d);
  client = c;
  // HT-179: a message sent from this browser has no label over it in the chat; one from any other device has
  setWebDevice(c.deviceId);
  selected = startHost(d);
  startOn(selected);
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
        if (!d.hosts.some((h) => h.hostId === id)) throw new Error(NOT_LISTED);
        selected = id;
        localStorage.setItem(LAST_COMPUTER, id);
        c.connect(id).catch(() => {});
        return null;
      }
      case "host_notify_when_back": return null;
      case "host_check_again": {
        // HT-178: the account's list first (it may have signed in again, or woken), then the computer itself
        const id = String(a.hostId ?? selected).toLowerCase();
        await readComputers().catch(() => {});
        const h = d.hosts.find((x) => x.hostId === id);
        if (h && !h.signedOut) await c.connect(id).catch(() => {});
        return hostList().find((x) => x.id === id) ?? null;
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
  const gone = new Set<string>();
  c.onChange(() => {
    for (const h of c.hosts()) {
      if (h.state === "connected") {
        everUp.add(h.id);
        // a session that just came up: notifications, and its projects (HT-178)
        if (!up.has(h.id)) { up.add(h.id); pushOnConnect(c, h.id); readDirectory(c, h.id); }
      } else up.delete(h.id);
      if (h.state === "offline") noteOffline(h.id); else offlineSince.delete(h.id);
      // a computer ended the session as if this browser were removed: the account's list says whether it still is its own
      if (h.state === "removed") { if (!gone.has(h.id)) { gone.add(h.id); void readComputers(); } } else gone.delete(h.id);
    }
    void emit("hosts-changed", hostList());
  });
  c.onRefused = (hostId, e) => {
    if (e.status === 401) { refused(e); return; }
    // Hersir Cloud refused a computer's channel: the account's list says why (it left the account, or signed out)
    if (e.status === 403 && hostId) void readComputers();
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
    // HT-171: a card was taken or let go: "Taken by" on the board and the card
    if (event === "claim.changed") cloudClaimChanged(ws);
  };
  // HT-138: the shared boards on app.hersir.dev, kept current from each workspace's feed: on the ring, every 30 seconds
  // while Reverb can't be reached, and once at each reconnect
  startCloud({ device: d, relayUp: () => c.relayUp(), relay: () => c.relay() });
  // HT-178: the account's channel from the start, so a computer that signs in shows up by itself; and at each reconnect
  // the list is read again (an event may have been missed meanwhile)
  c.onRelay = (on) => { if (on) { cloudReconnected(); readSoon(); } };
  c.relay();
  // HT-178: the account's devices changed (`device.added`, `device.removed`, and a computer that came online or went):
  // the list is read again, and the sessions follow it. This device removed: the read gets 401 `removed`.
  c.onAccount = (event, data) => {
    teamsEvent(event, data);
    if (event.startsWith("device.")) readSoon();
  };
  // sessions from the start, with what was kept: the chat's first reads find one, and the switcher knows how each is
  connectAll(c);
  void readComputers();
  // HT-150: a computer asleep is asked again now and then, and when the PWA shows again; HT-178: the account's list too
  setInterval(() => { if (client === c) wakeCheck(c); }, WAKE_EVERY);
  setInterval(() => { if (client === c && !document.hidden) void readComputers(); }, READ_EVERY);
  document.addEventListener("visibilitychange", () => {
    if (client !== c || document.hidden) return;
    wakeCheck(c);
    if (Date.now() - lastRead > 10_000) void readComputers();
  });
  window.addEventListener("pagehide", () => c.close());
  return c;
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
  if (inviteToken()) return { kind: "invite" };
  // HT-178: the computers kept from the last read show at once; with none kept, the account's list is read first
  if (device.hosts.length === 0 && !placeWithoutComputer()) return { kind: "looking", problem: null };
  return { kind: "app" };
}

function Pwa() {
  const [screen, setScreen] = useState<Screen>(() => { const s = first(); shown = s.kind; return s; });
  // the screen can change from the account's list before the first effect runs
  setScreenTo = setScreen;
  // HT-178: an old pairing link says pairing isn't needed any more
  const [note, setNote] = useState<string | null>(oldPairLink ? PAIRING_GONE : null);
  const [online, setOnline] = useState(() => navigator.onLine !== false);
  useEffect(() => { showNote = setNote; return () => { showNote = null; }; }, []);
  useEffect(() => {
    // back online: the account's list and the computers are tried again at once (S8)
    const on = () => { setOnline(true); if (client) { connectAll(client); void readComputers(); } };
    const off = () => setOnline(false);
    window.addEventListener("online", on);
    window.addEventListener("offline", off);
    return () => { window.removeEventListener("online", on); window.removeEventListener("offline", off); };
  }, []);
  useEffect(() => { if (device && !lapsed(device)) { void renew(device); void resubscribe(device); } }, []);
  // HT-178: with no computer yet, Hersir Cloud is asked now and then too, in case the computer's `device.added` is lost
  useEffect(() => {
    if (screen.kind !== "none") return;
    const t = setInterval(() => { if (!document.hidden) void readComputers(); }, NONE_EVERY);
    return () => clearInterval(t);
  }, [screen.kind]);
  const d = device;
  const settings = useMemo<SettingsModel | null>(() => d && {
    phone: d.name ?? deviceName(),
    account: d.account?.email ?? null,
    pushState,
    allow: () => allow(d, pushOnComputers),
    turnOff: () => turnOff(d, pushOnComputers),
    test: testNotification,
    kinds: pushKinds,
    signOut: () => signOutByHand(d),
  }, [d]);
  const home = () => {
    if (d && (d.hosts.length > 0 || placeWithoutComputer())) { go({ kind: "app" }); return; }
    go({ kind: "looking", problem: null });
    void readComputers();
  };
  const signIn = (via: SignInVia) => startSignIn(CLOUD.server, undefined, via);
  switch (screen.kind) {
    case "broken":
      return createElement("div", { className: "web-empty" }, createElement("h1", null, "Hersir"), createElement("p", null, screen.why));
    case "signin":
      return createElement(SignIn, { problem: screen.problem, onSignIn: signIn, install: inIosTab(), note });
    case "again":
      return createElement(SignInAgain, {
        problem: screen.problem, onSignIn: signIn, hosts: d?.hosts.map((h) => h.name) ?? [], account: d?.account?.email || null,
      });
    case "signedout":
      return createElement(SignedOut, { hosts: screen.hosts, onSignIn: signIn });
    case "failed":
      return createElement(SignInFailed, { problem: screen.problem, via: screen.via, onSignIn: signIn });
    case "looking":
    case "none":
      if (!d) return null;
      startClient(d);
      if (!online) return createElement(NoConnection, { hosts: [], onRetry: () => setOnline(navigator.onLine !== false) });
      if (screen.kind === "none") return createElement(NoComputer, { note });
      return createElement(Looking, { problem: screen.problem, onRetry: () => { go({ kind: "looking", problem: null }); void readComputers(); } });
    case "invite": {
      const token = inviteToken();
      const done = () => sessionStorage.removeItem(INVITE_KEY);
      if (!d) return createElement(InviteSignedOut, { onSignIn: signIn });
      if (!token) { location.hash = "#/chat"; return createElement(Wait, { go: home }); }
      return createElement(InviteSignedIn, {
        d, token, onSignIn: signIn,
        onOpen: (w: { id: string }) => { done(); location.hash = wsHref(w.id); go({ kind: "app" }); },
        onHome: () => { done(); location.hash = "#/chat"; home(); },
      });
    }
    case "app": {
      if (!d) return null;
      const c = startClient(d);
      return createElement(WebApp, {
        retry: () => { connectAll(c); void readComputers(); return (selected ? c.connect(selected) : Promise.resolve()).finally(() => setOnline(navigator.onLine !== false)); },
        refresh: () => { void readComputers(); },
        note, closeNote: () => setNote(null), online, settings, device: d,
      });
    }
  }
}

root.render(createElement(Pwa));
