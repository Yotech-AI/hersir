// The account's computers (HT-178): signed in means connected. Every computer signed in to the same Hersir Cloud account
// is trusted by this browser, and this browser by it (HT-176, docs/remote.md, *The account's devices*): nothing pairs them.
//
// - `computers`: the account's computers as Hersir Cloud lists them (`GET /devices`, kind `desktop`, not this browser),
//   each with the keys it registered at sign-in, whether it is online now, whether Use from other devices is on there, and
//   when it was last seen. The sessions (client.ts) start with these keys, and the switcher lists the same computers: the
//   list and the connection read one source, so a computer listed as on is never refused as not signed in.
// - A computer the account lists as removed (`revoked_at`), or that has no keys there (it hasn't signed in with this
//   Hersir yet), is signed out: it stays in the list with "Signed out. Sign in on that computer.", and nothing tries it.
//
// HT-178 took out what paired: the QR link (`/pair#…`), the request a computer had to answer, and its two numbers. An old
// `/pair#…` link opens the app and says `PAIRING_GONE`.
import type { WebDevice, WebHost } from "./device";
import { CloudError, refusalOf } from "./errors";
import { fromBase64, type Bytes } from "./noise";
import type { HostProject } from "../types";

export { CloudError, signedOut } from "./errors";

/** What an old pairing link (`/pair#…`) says once it opens the app. Word for word. */
export const PAIRING_GONE = "Pairing isn't needed any more. You're connected once you're signed in.";
/** With no computer on the account yet: the one sentence, and no button. Word for word. */
export const NO_COMPUTER = "Sign in to Hersir on your computer with the same account. It shows up here by itself.";
/** A computer the account lists as signed out or removed, in the list. Word for word. */
export const SIGNED_OUT_LINE = "Signed out. Sign in on that computer.";

/** One call to Hersir Cloud's API (`/api/v1`) with the device's token: its JSON answer, or a CloudError. */
export async function cloud(d: WebDevice, method: string, path: string, body?: unknown): Promise<unknown> {
  const r = await fetch(`${d.server}/api/v1${path}`, {
    method,
    headers: { Authorization: `Bearer ${d.token}`, Accept: "application/json", ...(body !== undefined ? { "Content-Type": "application/json" } : {}) },
    body: body !== undefined ? JSON.stringify(body) : undefined,
    credentials: "omit",
    cache: "no-store",
  }).catch(() => null);
  if (!r) throw new CloudError("Hersir Cloud can't be reached. Check this phone's connection.", 0, "offline");
  const text = await r.text();
  let doc: unknown = null;
  try { doc = text.trim() ? JSON.parse(text) : null; } catch { /* not JSON */ }
  if (!r.ok) {
    const { code, message: m } = refusalOf(doc);
    throw new CloudError(m || `Hersir Cloud answered ${r.status} to ${method} ${path}.`, r.status, code);
  }
  return doc;
}

/** One of the account's devices, as `GET /devices` lists it. */
export type AccountDevice = {
  id: string; name: string; kind: string; online?: boolean; remote_on?: boolean; revoked_at?: number | null; last_seen_at?: number | null;
  box_pub?: string; sign_pub?: string;
};

/** The account's devices. */
export async function accountDevices(d: WebDevice): Promise<AccountDevice[]> {
  const list = await cloud(d, "GET", "/devices");
  return Array.isArray(list) ? list.filter((x): x is AccountDevice => !!x && typeof x.id === "string" && typeof x.name === "string") : [];
}

function key32(text: unknown): Bytes | null {
  const b = typeof text === "string" ? fromBase64(text) : null;
  return b && b.length === 32 ? b : null;
}

/** One of the account's computers: its keys as the account has them (32 bytes each), whether it is online now and has
 *  Use from other devices on, when it was last seen, and whether it is signed out (removed on the account, or no keys). */
export type Computer = {
  id: string; name: string; online: boolean; remoteOn: boolean; lastSeenAt: number | null; boxPub: Bytes | null; signPub: Bytes | null;
  signedOut: boolean;
};

/** Whether an account device is a computer (not a phone or a browser). */
export const isComputer = (x: Pick<AccountDevice, "kind">) => x.kind === "desktop" || x.kind === "computer";

/** The account's computers (`GET /devices`: kind `desktop`, not this browser): online ones first, then by name; the
 *  signed-out ones last. */
export async function computers(d: WebDevice): Promise<Computer[]> {
  const all = await accountDevices(d);
  const out: Computer[] = all
    .filter((x) => isComputer(x) && x.id.toLowerCase() !== d.deviceId)
    .map((x) => {
      const boxPub = key32(x.box_pub);
      const signedOut = !!x.revoked_at || !boxPub;
      return {
        id: x.id.toLowerCase(), name: x.name, online: !signedOut && !!x.online, remoteOn: x.remote_on !== false,
        lastSeenAt: typeof x.last_seen_at === "number" ? x.last_seen_at : null, boxPub, signPub: key32(x.sign_pub), signedOut,
      };
    });
  return out.sort((a, b) => Number(a.signedOut) - Number(b.signedOut) || Number(b.online) - Number(a.online) || a.name.localeCompare(b.name));
}

/** A computer as this browser keeps it (device.ts): the keys and state Hersir Cloud lists now, and its projects as it
 *  last told them (`remote_directory`), kept from `known`. */
export function hostOf(c: Computer, known?: WebHost | null): WebHost {
  return {
    hostId: c.id, name: c.name, boxPub: c.boxPub ?? new Uint8Array(0), ...(c.signPub ? { signPub: c.signPub } : {}),
    pairedAt: known?.pairedAt ?? Date.now(),
    online: c.online, remoteOn: c.remoteOn, lastSeenAt: c.lastSeenAt, signedOut: c.signedOut,
    ...(known?.projects ? { projects: known.projects } : {}),
  };
}

/** A computer's projects from its `remote_directory` answer: the fields the lists show, or null when it isn't one. */
export function directoryProjects(answer: unknown): HostProject[] | null {
  const list = (answer as { projects?: unknown } | null)?.projects;
  if (!Array.isArray(list)) return null;
  const out: HostProject[] = [];
  for (const p of list as Record<string, unknown>[]) {
    if (!p || typeof p.id !== "string" || typeof p.name !== "string") continue;
    out.push({
      id: p.id, key: typeof p.key === "string" ? p.key : "", name: p.name,
      color: typeof p.color === "string" ? p.color : null, repoUrl: typeof p.repoUrl === "string" ? p.repoUrl : null,
    });
  }
  return out;
}
