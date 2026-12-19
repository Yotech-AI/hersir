// HT-150 (design/pwa-2/README.md, *The chat* 5 and 6; C6 and C7): what the phone keeps of the chat in the page's storage,
// per computer, so the chat can still be drawn while the phone has no network or the computer sleeps:
// - the chat you write in (its id) and the Chief (what the chat needs of it to draw: no instructions), kept each time the
//   chat shows them;
// - the messages written meanwhile, which wait here in the order written, until the phone is online and the computer is
//   connected again (ChatThread sends them then, one at a time). Cancel takes one out.
// One localStorage entry (hersir.chat.outbox), read inside try/catch: the tests run in Node. Signing out, or a computer
// that removed this phone, forgets it (web/main.ts).
import { useSyncExternalStore } from "react";
import type { Member } from "../../types";

export const OUTBOX_KEY = "hersir.chat.outbox";

/** A message written while it couldn't go: the chat it is for, its text and files, what it answers (the Chief's question
 *  the box answered, HT-7), and when it was written. */
export type WaitingMessage = { key: string; thread: string; text: string; files: string[]; answers?: string; at: number };

/** What the phone keeps for one computer. */
export type KeptChat = { thread: string | null; agent: Member | null; waiting: WaitingMessage[] };

/** What of the Chief the chat needs to draw it without the computer. */
const AGENT_FIELDS = ["actorId", "name", "kind", "roleKey", "title", "handle", "status", "isLead", "chatEnabled", "adapter", "model", "effort"] as const;

const strings = (v: unknown): v is string[] => Array.isArray(v) && v.every((s) => typeof s === "string");

function waitingOf(v: unknown): WaitingMessage | null {
  if (!v || typeof v !== "object") return null;
  const w = v as Partial<WaitingMessage>;
  if (typeof w.key !== "string" || typeof w.thread !== "string" || typeof w.text !== "string" || !strings(w.files)) return null;
  return {
    key: w.key, thread: w.thread, text: w.text, files: w.files, at: typeof w.at === "number" ? w.at : 0,
    ...(typeof w.answers === "string" ? { answers: w.answers } : {}),
  };
}

function agentOf(v: unknown): Member | null {
  if (!v || typeof v !== "object") return null;
  const a = v as Partial<Member>;
  if (typeof a.actorId !== "string" || typeof a.name !== "string") return null;
  return liteAgent(a as Member);
}

/** The Chief as kept: only the fields the chat reads. */
export function liteAgent(a: Member): Member {
  const out: Record<string, unknown> = {};
  for (const k of AGENT_FIELDS) if (a[k] !== undefined) out[k] = a[k];
  return {
    kind: "agent", roleKey: "", handle: "", status: "active", isLead: true, chatEnabled: true,
    ...out,
  } as Member;
}

function keptOf(v: unknown): KeptChat | null {
  if (!v || typeof v !== "object") return null;
  const k = v as Partial<KeptChat>;
  const waiting = Array.isArray(k.waiting) ? k.waiting.map(waitingOf).filter((w): w is WaitingMessage => !!w) : [];
  const thread = typeof k.thread === "string" ? k.thread : null;
  const agent = agentOf(k.agent);
  if (!thread && !agent && waiting.length === 0) return null;
  return { thread, agent, waiting };
}

/** What localStorage keeps, by computer; nothing kept, or something unreadable, is none. */
export function outboxOf(kept: string | null): Record<string, KeptChat> {
  const out: Record<string, KeptChat> = {};
  try {
    const all: unknown = JSON.parse(kept ?? "{}");
    if (!all || typeof all !== "object" || Array.isArray(all)) return out;
    for (const [host, v] of Object.entries(all as Record<string, unknown>)) {
      const k = keptOf(v);
      if (k) out[host] = k;
    }
  } catch { /* unreadable: none */ }
  return out;
}

/** Read once from localStorage (null: not yet); each change makes a new object, so a hook sees it. */
let memory: Record<string, KeptChat> | null = null;
const subs = new Set<() => void>();

function read(): string | null { try { return localStorage.getItem(OUTBOX_KEY); } catch { return null; } }

function all(): Record<string, KeptChat> {
  if (!memory) memory = outboxOf(read());
  return memory;
}

function put(next: Record<string, KeptChat>) {
  memory = next;
  try {
    if (Object.keys(next).length === 0) localStorage.removeItem(OUTBOX_KEY);
    else localStorage.setItem(OUTBOX_KEY, JSON.stringify(next));
  } catch { /* private mode, or full: memory still has it */ }
  for (const f of [...subs]) { try { f(); } catch { /* a listener's own */ } }
}

function change(host: string, f: (k: KeptChat) => KeptChat) {
  const was = all()[host] ?? { thread: null, agent: null, waiting: [] };
  const now = f(was);
  if (now === was) return;
  const next = { ...all() };
  if (!now.thread && !now.agent && now.waiting.length === 0) delete next[host];
  else next[host] = now;
  put(next);
}

/** What the phone keeps for `host`, if anything. */
export function keptChat(host: string | null | undefined): KeptChat | null {
  return host ? all()[host] ?? null : null;
}

const same = (a: Member | null, b: Member) => !!a && AGENT_FIELDS.every((k) => (a[k] ?? null) === (b[k] ?? null));

/** The chat you write in on `host`, and its Chief, as the chat just read them: kept when they changed. */
export function rememberChat(host: string, thread: string, agent: Member) {
  const lite = liteAgent(agent);
  change(host, (k) => (k.thread === thread && same(k.agent, lite) ? k : { ...k, thread, agent: lite }));
}

let seq = 0;
/** A message that can't go now: it waits on the phone, after those written before it. */
export function addWaiting(host: string, w: { thread: string; text: string; files: string[]; answers?: string }): WaitingMessage {
  const m: WaitingMessage = {
    key: `wait-${Date.now().toString(36)}-${(++seq).toString(36)}`, thread: w.thread, text: w.text, files: [...w.files], at: Date.now(),
    ...(w.answers ? { answers: w.answers } : {}),
  };
  change(host, (k) => ({ ...k, waiting: [...k.waiting, m] }));
  return m;
}

/** A waiting message went, or Cancel took it out. */
export function dropWaiting(host: string, key: string) {
  change(host, (k) => (k.waiting.some((w) => w.key === key) ? { ...k, waiting: k.waiting.filter((w) => w.key !== key) } : k));
}

/** Forgets what the phone keeps for `host` (a computer that removed it), or for every computer (Sign out). */
export function forgetOutbox(host?: string) {
  if (host === undefined) { put({}); return; }
  if (!all()[host]) return;
  const next = { ...all() };
  delete next[host];
  put(next);
}

/** Whether a send failed because the phone or the computer went (the computer's sentences as web/client.ts and
 *  lib/remote.ts say them: "PC is offline.", "PC went offline before it answered. …"), not because the computer refused
 *  it. */
export function lostConnection(e: unknown, host: string): boolean {
  if (typeof navigator !== "undefined" && navigator.onLine === false) return true;
  const m = e instanceof Error ? e.message : String(e);
  return !!host && (m === `${host} is offline.` || m.startsWith(`${host} went offline before it answered`));
}

/** Tests: what was read from localStorage is read again. */
export function resetOutbox() { memory = null; }

const subscribe = (f: () => void) => { subs.add(f); return () => { subs.delete(f); }; };

/** What the phone keeps for `host`, kept live. */
export function useKeptChat(host: string | null | undefined): KeptChat | null {
  return useSyncExternalStore(subscribe, () => keptChat(host), () => keptChat(host));
}
