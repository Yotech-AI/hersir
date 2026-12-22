// Notifications and installing, the page's side (GA-400; research 3.14; GA-321's S5 to S7):
//
// - the service worker (`/sw.js`, sw.ts) is registered at the start;
// - **Allow notifications** asks the browser from the tap itself (iOS asks only from one), subscribes with Hersir Cloud's
//   VAPID public key (`VITE_VAPID_PUBLIC_KEY`, set when the PWA is built), sends the subscription with
//   `PUT /devices/me/push`, then `remote_push_set { "on": true }` to each computer that is connected; the others get it
//   when they connect (main.ts), so each paired computer has it;
// - **turning it off** sends `remote_push_set { "on": false }`, `DELETE /devices/me/push`, and drops the subscription;
// - in Safari on iPhone, outside the Home Screen, no web app gets pushes: Allow notifications opens I1 (HT-154, was S5)
//   instead;
// - HT-154 (N1): under that, each computer has its own switch per kind for this phone, which `remote_push_kinds` reads and
//   sets there (`PushKinds`); Turn off notifications still stops them all.
//
// Whether notifications are on is the browser's: a push subscription, with the permission granted.
import { cloud } from "./pair";
import type { WebDevice } from "./device";

/** Hersir Cloud's VAPID public key (base64url), given when the PWA is built; "" in a build without it. */
export const VAPID: string = ((import.meta.env?.VITE_VAPID_PUBLIC_KEY as string | undefined) ?? "").trim();
/** The service worker's address; its scope is the whole PWA. */
export const WORKER = "/sw.js";

export type PushState =
  /** Safari on iPhone or iPad, in a tab: only the Home Screen app gets pushes (S5). */
  | "install"
  /** This browser has no service workers, push or notifications. */
  | "unsupported"
  /** The browser blocks Hersir's notifications: only its settings can allow them again. */
  | "blocked"
  | "off"
  | "on";

/** GA-321's sentences, word for word where it has them. */
export const BLOCKED = "Notifications are blocked for Hersir. Turn them on in your phone's settings: Notifications → Hersir.";
export const UNSUPPORTED = "This browser can't show notifications from Hersir.";
export const NO_KEY = "Notifications can't be turned on in this version of Hersir.";
export const TEST_TITLE = "Hersir: notifications work on this phone.";

type Nav = Navigator & { standalone?: boolean };

/** Safari on an iPhone or iPad, in a tab: `navigator.standalone` is false there, and true in the Home Screen app; other
 *  browsers don't have it. A Mac's Safari has no touch. */
export function inIosTab(nav: Nav = navigator): boolean {
  return nav.standalone === false && (nav.maxTouchPoints ?? 0) > 0;
}

/** Whether this browser can get pushes at all. */
export function pushSupported(): boolean {
  return typeof navigator !== "undefined" && "serviceWorker" in navigator && typeof window !== "undefined"
    && "PushManager" in window && "Notification" in window;
}

/** Registers the service worker (at the start). Nothing in a browser without them, and nothing when it can't. */
export function registerWorker(): void {
  if (typeof navigator === "undefined" || !("serviceWorker" in navigator)) return;
  navigator.serviceWorker.register(WORKER, { scope: "/" }).catch(() => {});
}

export const NOT_STARTED = "Hersir's service worker didn't start. Reload the page and try again.";

/** The worker's registration once it is active (a push subscription needs that; on a first visit it may still be
 *  installing), registering it again if it has none (a browser that dropped it). */
async function registration(): Promise<ServiceWorkerRegistration> {
  if (!(await navigator.serviceWorker.getRegistration("/"))) await navigator.serviceWorker.register(WORKER, { scope: "/" });
  let timer: ReturnType<typeof setTimeout> | undefined;
  const late = new Promise<never>((_, reject) => { timer = setTimeout(() => reject(new Error(NOT_STARTED)), 15_000); });
  try {
    return await Promise.race([navigator.serviceWorker.ready, late]);
  } finally {
    clearTimeout(timer);
  }
}

async function subscription(): Promise<PushSubscription | null> {
  const reg = await navigator.serviceWorker.getRegistration("/");
  return (await reg?.pushManager.getSubscription()) ?? null;
}

/** Whether this phone gets notifications now, or why not. */
export async function pushState(): Promise<PushState> {
  if (inIosTab()) return "install";
  if (!pushSupported()) return "unsupported";
  if (Notification.permission === "denied") return "blocked";
  if (Notification.permission !== "granted") return "off";
  try {
    return (await subscription()) ? "on" : "off";
  } catch {
    return "off";
  }
}

/** A VAPID public key's bytes (base64url, as Hersir Cloud's RUNBOOK gives it). */
export function vapidKey(b64url: string): Uint8Array<ArrayBuffer> {
  const s = atob(b64url.replace(/-/g, "+").replace(/_/g, "/") + "===".slice((b64url.length + 3) % 4));
  const out = new Uint8Array(new ArrayBuffer(s.length));
  for (let i = 0; i < s.length; i++) out[i] = s.charCodeAt(i);
  return out;
}

/** HT-154 (N1): a computer's switches per kind for this phone, as `remote_push_kinds` names them: the Chief asks
 *  something, an agent asks to run something, a card is ready for review, a run failed. */
export type PushKinds = { chief: boolean; agentAsks: boolean; review: boolean; runFailed: boolean };
/** What a computer has until this phone sets its switches: on, on, on, off. */
export const PUSH_KINDS: PushKinds = { chief: true, agentAsks: true, review: true, runFailed: false };

/** `remote_push_kinds`' answer as switches: each one the computer gave, its default for one it didn't. */
export function kindsOf(answer: unknown): PushKinds {
  const k = (answer as { kinds?: Record<string, unknown> } | null)?.kinds ?? {};
  const one = (name: keyof PushKinds) => (typeof k[name] === "boolean" ? k[name] as boolean : PUSH_KINDS[name]);
  return { chief: one("chief"), agentAsks: one("agentAsks"), review: one("review"), runFailed: one("runFailed") };
}

/** Tells the paired computers to send this phone pushes, or to stop: `remote_push_set` on each that is connected now.
 *  What it gives back: a sentence for each computer that refused. */
export type SetOnComputers = (on: boolean) => Promise<string[]>;

/** The computers' refusals as one error. */
const refused = (failed: string[]): void => { if (failed.length) throw new Error(failed.join(" ")); };

/** Allow notifications, from the tap: the browser's question first (nothing awaited before it, so the tap still counts),
 *  then the subscription, Hersir Cloud, and the computers. "blocked" or "off" when the question was answered no or
 *  closed. A subscription Hersir Cloud didn't take is dropped again. */
export async function allow(d: WebDevice, onComputers: SetOnComputers): Promise<PushState> {
  if (!VAPID) throw new Error(NO_KEY);
  const answer = await Notification.requestPermission();
  if (answer === "denied") return "blocked";
  if (answer !== "granted") return "off";
  const reg = await registration();
  const sub = (await reg.pushManager.getSubscription())
    ?? await reg.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: vapidKey(VAPID) });
  try {
    await cloud(d, "PUT", "/devices/me/push", sub.toJSON());
  } catch (e) {
    await sub.unsubscribe().catch(() => false);
    throw e;
  }
  refused(await onComputers(true));
  return "on";
}

/** Turns notifications off: the computers first, then Hersir Cloud's copy, then the browser's subscription. A Hersir
 *  Cloud that can't be reached leaves them on (the error says why); one that already has none is fine. */
export async function turnOff(d: WebDevice, onComputers: SetOnComputers): Promise<PushState> {
  const failed = await onComputers(false);
  await cloud(d, "DELETE", "/devices/me/push").catch((e: { status?: number }) => { if (e?.status !== 404) throw e; });
  await (await subscription())?.unsubscribe().catch(() => false);
  refused(failed);
  return pushState();
}

/** At the start, with notifications on: the subscription to Hersir Cloud again (it drops one that a push service said
 *  is gone, research 5.8's 409 `no_subscription`). Quietly. */
export async function resubscribe(d: WebDevice): Promise<void> {
  if ((await pushState()) !== "on") return;
  const sub = await subscription();
  if (sub) await cloud(d, "PUT", "/devices/me/push", sub.toJSON()).catch(() => {});
}

/** Send a test notification (S7): shown by the service worker, as a push's is. */
export async function testNotification(): Promise<void> {
  const reg = await registration();
  await reg.showNotification(TEST_TITLE, { tag: "hersir-test", icon: "/icon-192.png", data: { url: "#/settings", host: null } });
}

/** Persistent storage, once signed in (research 3.14; HT-178): the device's keys, which are its sign-in, stay where the browser
 *  grants it. */
export function keepStorage(): void {
  const s = typeof navigator !== "undefined" ? navigator.storage : undefined;
  if (!s?.persist) return;
  void s.persisted().then((yes) => (yes ? true : s.persist())).catch(() => false);
}
