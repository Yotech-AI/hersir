// Hersir on your other computers (GA-328): the words of GA-317's sheets B and C (design/hersir-cloud.md → Every text, word
// for word), with the host's own name in place of "PC" and the device's in place of "MacBook". Times are Unix milliseconds.
import type { Host, HostState, RemoteAction, RemoteDevice, RepoElsewhere } from "../types";
import { backupWhen } from "./backups";
import { whenLabel } from "./limits";

/** A host's state that can't show its workspace: anything but this computer and a connected host. */
export const isReachable = (s: HostState) => s === "this" || s === "connected";

/** "09:12" today, "yesterday 18:40", "Tue 18 Nov, 09:12" before. */
export const since = (ms: number, now: number) => whenLabel(ms, now);

/** This computer's kind, as the texts name it: "this Mac", "this PC", or "this computer" on Linux. */
export function thisKind(): string {
  const p = typeof navigator !== "undefined" ? `${navigator.platform ?? ""} ${navigator.userAgent ?? ""}` : "";
  if (/Mac/i.test(p)) return "this Mac";
  if (/Win/i.test(p)) return "this PC";
  return "this computer";
}

/** A computer's mark (Settings → Hersir Cloud → Computers): the host's initials ("PC", "MB" for "MacBook Pro"), at most two letters. */
export function initials(name: string): string {
  const words = name.trim().split(/[\s\-_.]+/).filter(Boolean);
  if (words.length === 0) return "?";
  if (words.length === 1) {
    const w = words[0];
    // "MacBook" → "MB": its capitals when it has two; else its first two letters
    const caps = w.replace(/[^A-Z0-9]/g, "");
    return (caps.length >= 2 ? caps.slice(0, 2) : w.slice(0, 2)).toUpperCase();
  }
  return (words[0][0] + words[1][0]).toUpperCase();
}

/** The tooltip of the chip that says you work on another computer (HT-43): "On PC · connected", "On PC · offline since 09:12". */
export function hostSign(h: Pick<Host, "name" | "state" | "offlineSince">, now: number): string {
  return `On ${h.name} · ${hostWord(h, now)}`;
}

/** How a host stands, after its name: "connected", "connecting…", "offline since 09:12", "remote use is off", … */
export function hostWord(h: Pick<Host, "name" | "state" | "offlineSince">, now: number): string {
  switch (h.state) {
    case "this": return "this computer";
    case "connected": return "connected";
    case "connecting": return "connecting…";
    case "offline": return h.offlineSince != null ? `offline since ${since(h.offlineSince, now)}` : "offline";
    case "remote_off": return "remote use is off";
    case "old_version": return `update Hersir on ${h.name}`;
    case "removed": return "removed this device";
    case "signed_out": return "signed out";
  }
}

// ---- Settings → Hersir Cloud → Computers (HT-43), on a device

/** The section's line. */
export const COMPUTERS_TEXT = "The computers whose projects this window can show.";

/** A computer's state in its row: "This computer", "Connected", "Offline since 09:12", "Remote use is off", … */
export function computerState(h: Pick<Host, "name" | "state" | "offlineSince">, now: number): string {
  const w = hostWord(h, now);
  return w.charAt(0).toUpperCase() + w.slice(1);
}

/** A computer's count, in words: "1 needs you", "3 need you". */
export const needYou = (n: number) => `${n} need${n === 1 ? "s" : ""} you`;

/** "EUQR, GA and its other projects", "EUQR and GA", "EUQR". */
function projectsPhrase(keys: string[]): string {
  if (keys.length <= 1) return keys[0] ?? "";
  if (keys.length === 2) return `${keys[0]} and ${keys[1]}`;
  return `${keys[0]}, ${keys[1]} and its other projects`;
}

/** The offline page's sentence (3.11), when the host didn't send its own: "Since today 09:12. EUQR, GA and its other
 *  projects are on PC, and Hersir keeps no copies of them, so they open again when PC is on, awake and running Hersir." */
export function offlineText(h: Pick<Host, "name" | "offlineSince" | "projects">, now: number): string {
  const when = h.offlineSince != null ? `Since ${backupWhen(h.offlineSince, now)}. ` : "";
  const keys = h.projects.map((p) => p.key || p.name);
  const back = `when ${h.name} is on, awake and running Hersir.`;
  if (keys.length === 0) return `${when}Its projects are on ${h.name}, and Hersir keeps no copies of them, so they open again ${back}`;
  if (keys.length === 1) return `${when}${keys[0]} is on ${h.name}, and Hersir keeps no copies of it, so it opens again ${back}`;
  return `${when}${projectsPhrase(keys)} are on ${h.name}, and Hersir keeps no copies of them, so they open again ${back}`;
}

/** The offline page's title and sentence for each state a host's workspace can't open in (3.11, C2 and C3). */
export function pageOf(h: Host, now: number): { title: string; text: string } {
  switch (h.state) {
    case "connecting": return { title: `Connecting to ${h.name}…`,
      text: `Hersir is reaching ${h.name} through Hersir Cloud. After 10 seconds without an answer, ${h.name} shows as offline.` };
    case "remote_off": return { title: `Remote use is off on ${h.name}`,
      text: `Turn it on in Hersir on ${h.name}: Settings → Hersir Cloud → Use from other devices` };
    case "old_version": return { title: `${h.name} runs an older Hersir`, text: `Update Hersir on ${h.name} to use it from here` };
    case "removed": return { title: `This device was removed from ${h.name}`, text: `Sign in to Hersir Cloud here again to use ${h.name}: Settings → Hersir Cloud` };
    // HT-178: on app.hersir.dev, a computer the account lists as signed out or removed
    case "signed_out": return { title: `${h.name} is signed out`, text: `Sign in to Hersir on ${h.name} with the same account. It shows up here by itself.` };
    default: return { title: `${h.name} is offline`, text: h.message?.trim() || offlineText(h, now) };
  }
}

/** The plan ended (RemoteStatus.problem "plan"): every host's page says so. */
export const PLAN_ENDED_TITLE = "Hersir Cloud's plan ended";

/** The band of a host that went offline while its page was open. */
export const bandText = (name: string, at: number) =>
  `${name} went offline at ${whenLabel(at, at)}. What you see may be out of date; changes can't be sent.`;

/** What the window refuses at once while its host can't be reached (never queued). */
export const offlineRefusal = (name: string) => `${name} is offline.`;

/** Host-only places. */
export const editorElsewhere = (name: string) => `The Editor works on ${name} itself.`;
export const terminalElsewhere = (name: string) => `The terminal works on ${name} itself.`;
export const changeOn = (name: string) => `Change this on ${name}`;

// ---- HT-177: which computer a thing is on ----
// One small label with the computer's name as Hersir Cloud lists it ("linux pc"), only on things from another computer (or
// the phone): this computer's own have none (ComputerLabel.tsx).

/** At the top of a project that runs on another computer: "Runs on linux pc". */
export const runsOnText = (name: string) => `Runs on ${name}`;

/** At the top of a project whose computer is offline: "linux pc is offline · last seen 09:12" ("yesterday 18:40", "Tue 18
 *  Nov, 09:12"); "linux pc is offline" while it isn't known when it was last seen. */
export function offlineTop(h: Pick<Host, "name" | "offlineSince">, now: number): string {
  return h.offlineSince != null ? `${h.name} is offline · last seen ${since(h.offlineSince, now)}` : `${h.name} is offline`;
}

/** At the top of a project on another computer: offline, it says so with when it was last seen (`offlineTop`); else "Runs on
 *  linux pc". */
export const projectTop = (h: Pick<Host, "name" | "state" | "offlineSince">, now: number): string =>
  h.state === "offline" ? offlineTop(h, now) : runsOnText(h.name);

/** The tooltip of a project of another computer in the rail: "HT: runs on linux pc", "HT: linux pc is offline". */
export const railTip = (project: string, h: Pick<Host, "name" | "state">): string =>
  `${project}: ${h.state === "offline" ? `${h.name} is offline` : `runs on ${h.name}`}`;

/** The device of your account a message of yours was written on, when it isn't this one (HT-177): the one its meta names
 *  (`device`, which the host's dispatch keeps for a message from another device), else, on another computer's workspace, that
 *  computer itself (a message typed there). `own`: this computer, or on app.hersir.dev this browser (HT-179, lib/webApp's
 *  `webDevice`). Null on this device's own messages, and without hosts (no label). */
export function messageDevice(meta: { device?: { id?: string; name?: string } | null } | null | undefined,
                              own: Pick<Host, "id"> | null, shown: Pick<Host, "id" | "name" | "state"> | null): { id: string; name: string } | null {
  if (!own) return null;
  const d = meta?.device;
  const from = d && typeof d.id === "string" && d.id
    ? { id: d.id, name: typeof d.name === "string" && d.name.trim() ? d.name.trim() : d.id }
    : shown && shown.state !== "this" ? { id: shown.id, name: shown.name } : null;
  return from && from.id.toLowerCase() !== own.id.toLowerCase() ? from : null;
}

/** The tooltip of a message's label: "Sent from linux pc". */
export const sentFromTip = (name: string) => `Sent from ${name}`;

// ---- Use from other devices, on a host (sheet B) ----

export const remoteText = (host: string) =>
  `Work on ${host}'s projects from your other computers and your phone.`;
const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);
export const useLabel = (host: string) => `Use ${host}'s projects from my other computers and my phone`;
export const useHint = (host: string) => `Through Hersir Cloud, end to end encrypted. ${cap(host)} must stay on.`;
export const awakeLabel = (host: string) => `Keep ${host} awake while this is on`;
export const AWAKE_HINT = "On by default without a battery. Hersir can't wake a computer that sleeps.";
/** HT-176: this computer isn't signed in to Hersir Cloud (its token ran out, it was signed out, or it never signed in):
 *  your devices can't reach it, and the others don't list it as on. Shown with Sign in. */
export const SIGNED_OUT = "Signed out of Hersir Cloud";
/** HT-176: the devices are the account's own: no pairing. */
export const DEVICES_HINT = "Every device signed in to your Hersir Cloud account. Remove one to sign it out.";
export const noDevices = (host: string) =>
  `No other devices yet. Sign in to Hersir Cloud on your other computer, or open app.hersir.dev on your phone, and it shows here to use ${host}.`;

/** A device's line after its name (HT-176): its kind, then connected, online or when it was last seen: " · desktop ·
 *  connected now", " · phone · online", " · desktop · last seen yesterday 18:40"; a device kept as Board and chat only
 *  before GA-381 says so at the end. */
export function deviceLine(d: Pick<RemoteDevice, "kind" | "connected" | "online" | "lastSeenAt" | "scope">, now: number): string {
  const kind = d.kind === "web" ? "phone" : "desktop";
  const seen = d.connected ? "connected now" : d.online ? "online" : d.lastSeenAt != null ? `last seen ${backupWhen(d.lastSeenAt, now)}` : "not seen yet";
  return ` · ${kind} · ${seen}${d.scope === "board" ? " · Board and chat only" : ""}`;
}

/** The host's sidebar line while devices are connected. */
export function connectedLine(names: string[]): string {
  if (names.length === 1) return `${names[0]} is connected`;
  if (names.length === 2) return `${names[0]} and ${names[1]} are connected`;
  return `${names.length} devices are connected`;
}

export const lastActionsTitle = (device: string) => `${device}'s last actions`;
export const lastActionsText = (device: string, host: string) => `What ${device} did on ${host} in the last 30 days, newest first.`;
/** HT-176: Remove from account (`DELETE /devices/{id}`). */
export const REMOVE_FROM_ACCOUNT = "Remove from account";
export const removeDeviceAsk = (device: string) => `Remove ${device} from your account?`;
export const removeDeviceText = (host: string) =>
  `It is signed out of Hersir Cloud and disconnected at once, and can no longer use ${host} or your other devices until it signs in again.`;

/** A last action's words (B8): the command in words, or null for a command shown as its own name. */
export function actionWords(a: Pick<RemoteAction, "cmd">): string | null {
  switch (a.cmd) {
    case "start_run": return "Ran";
    case "stop_run": return "Stopped";
    case "continue_run": case "continue_after_run_for_me": return "Continued";
    case "approve_pending_action": case "approve_pending_actions": return "Approved a call";
    case "discard_pending_action": return "Discarded a call";
    case "add_comment": return "Commented on";
    case "move_task": return "Moved";
    case "create_task": return "Added";
    case "update_task": return "Changed";
    case "send_chat": return "Wrote to the Chief in";
    case "dismiss_item": return "Dismissed a question in";
  }
  return null;
}

// ---- On a device (sheet C) ----

/** The repository note (A1, 3.11): one line per host, then what adding it here means. */
export function repoNote(list: RepoElsewhere[], now: number): { lines: string[]; after: string } {
  const here = thisKind();
  const hostOf = (r: RepoElsewhere) =>
    r.hostState === "offline" && r.offlineSince != null ? `${r.hostName} (offline since ${since(r.offlineSince, now)})` : r.hostName;
  const lines = list.map((r) => `This repository is already the project ${r.key} on ${hostOf(r)}.`);
  if (list.length === 1) {
    const r = list[0];
    return { lines, after: `Adding it here makes a separate project on ${here}, with its own cards, agents and runs; nothing is shared with ${r.key} on ${r.hostName}. To work on ${r.key}, show ${r.hostName} from Settings → Hersir Cloud → Computers.` };
  }
  return { lines, after: `Adding it here makes a separate project on ${here}, with its own cards, agents and runs; nothing is shared with them. To work on one, show its computer from Settings → Hersir Cloud → Computers.` };
}
