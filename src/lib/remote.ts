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
    case "removed": return { title: `This device was removed from ${h.name}`, text: `Pair it again from ${h.name}'s Settings → Hersir Cloud` };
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

// ---- Use from other devices, on a host (sheet B) ----

export const remoteText = (host: string) =>
  `Work on ${host}'s projects from your other computers and your phone.`;
const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);
export const useLabel = (host: string) => `Use ${host}'s projects from my other computers and my phone`;
export const useHint = (host: string) => `Through Hersir Cloud, end to end encrypted. ${cap(host)} must stay on.`;
export const awakeLabel = (host: string) => `Keep ${host} awake while this is on`;
export const AWAKE_HINT = "On by default without a battery. Hersir can't wake a computer that sleeps.";
export const noDevices = (host: string) => `No devices yet. Add your MacBook or your phone: each one joins with a code ${host} shows.`;

/** A device's line after its name: " · desktop · connected now · Everything", " · phone · 2 hours ago · Board and chat only". */
export function deviceLine(d: Pick<RemoteDevice, "kind" | "connected" | "lastSeenAt" | "scope">, now: number): string {
  const kind = d.kind === "web" ? "phone" : "desktop";
  const seen = d.connected ? "connected now" : d.lastSeenAt != null ? backupWhen(d.lastSeenAt, now) : "not connected yet";
  return ` · ${kind} · ${seen} · ${d.scope === "board" ? "Board and chat only" : "Everything"}`;
}

/** The host's sidebar line while devices are connected. */
export function connectedLine(names: string[]): string {
  if (names.length === 1) return `${names[0]} is connected`;
  if (names.length === 2) return `${names[0]} and ${names[1]} are connected`;
  return `${names.length} devices are connected`;
}

/** HT-174: Connect a phone (Add a device before): the button, the dialog's title and its line under the QR code. */
export const CONNECT_PHONE = "Connect a phone";
export const CONNECT_PHONE_TEXT = "Open app.hersir.dev on your phone and tap Connect a computer, or scan this with your phone's camera.";
/** The HP- code, as a smaller line under it, for another computer: "Another computer? Type this code there: HP-…". */
export const ANOTHER_COMPUTER = "Another computer? Type this code there:";
/** While the dialog asks Hersir Cloud for a slot, and for a new one once a slot ran out (after sleep). */
export const ASKING_CODE = "Asking Hersir Cloud for a code…";
/** A phone kept at once (HT-174): the dialog's title, and its line with the phone's name. It closes by itself. */
export const PHONE_CONNECTED = "Phone connected";
export const phoneConnectedText = (phone: string, host: string) => `${phone} can now use ${host}.`;
/** How long Phone connected shows before the dialog closes by itself. */
export const CONNECTED_CLOSE_MS = 3000;
export const EXPIRED = "This code has expired.";
export const joinAsk = (device: string, host: string) => `Add ${device} to ${host}?`;
/** HT-148: a signed-in phone's request, under the two numbers, and its no. */
export const CHECK_NUMBERS = "Check that the phone shows these two numbers.";
export const NOT_THIS_PHONE = "Not this phone";
/** What a device joining may do (GA-381): what you can do on the host, apart from what only the host itself does. There is no
 *  choice now: Board and chat only didn't hold (GA-375), and a limited mode comes back with the phone app. */
export const joinText = (host: string) =>
  `This device can do what you can do on ${host}, apart from what only ${host} itself does: the terminal, the editor, folders, accounts, backups and updates.`;
export const lastActionsTitle = (device: string) => `${device}'s last actions`;
export const lastActionsText = (device: string, host: string) => `What ${device} did on ${host} in the last 30 days, newest first.`;
export const removeDeviceAsk = (device: string) => `Remove ${device}?`;
export const removeDeviceText = (host: string) => `It is disconnected and signed out of Hersir Cloud at once, and can no longer use ${host}.`;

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

export const ADD_COMPUTER = "Add a computer";
export const addComputerText = () => `Your computers on Hersir Cloud that ${thisKind()} doesn't use yet. Pair one with the code it shows.`;
export const PHONE_LINE = "To add your phone, open app.hersir.dev on it.";
export const pairTitle = (host: string) => `Pair with ${host}`;
export const pairText = (host: string) => `Type the code ${host} shows in Settings → Hersir Cloud → Use from other devices → Connect a phone.`;
/** An account's computer not paired yet: " · online · not paired", " · offline since yesterday · not paired". */
export const unpairedLine = (online: boolean, lastSeenAt: number | null, now: number) =>
  ` · ${online ? "online" : lastSeenAt != null ? `offline since ${since(lastSeenAt, now)}` : "offline"} · not paired`;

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
