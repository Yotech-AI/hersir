// GA-420: a long chat opens at once. Its messages come in pages (chat_messages_page, src/api.ts): the newest 100 when it
// opens, then Show earlier messages asks for the 100 written before the first one it holds, and a change of the chat asks
// only for the messages after the oldest one that can still change. The last KEPT chats opened keep what they hold here,
// outside the page, so going back to one shows its messages at once; a window that shows another workspace, or its host
// back after being offline, lets them go. Pure but for that store, so it can be tested in Node.
import type { ChatMessage, ChatPage } from "../types";
import { linkedCards } from "./chatOpen";

/** How many chats keep their messages: the last ones opened. */
export const KEPT = 5;
/** How often a change asks again from the last message it got while the answer says there are more (`hasLater`), before
 *  it asks for the newest page instead. */
export const ROUNDS = 10;

/** A page as it came: a missing or partial answer (a fixture, a Hersir without chat_messages_page) is an empty page. */
export function pageOf(answer: unknown): ChatPage {
  const a = (answer && typeof answer === "object" ? answer : {}) as Partial<ChatPage>;
  return {
    messages: Array.isArray(a.messages) ? a.messages : [],
    hasEarlier: a.hasEarlier === true,
    hasLater: a.hasLater === true,
    linkedCards: Array.isArray(a.linkedCards) ? a.linkedCards : [],
    held: Array.isArray(a.held) ? a.held : [],
  };
}

/** What a chat holds of its messages. `messages`: its newest ones in the order written, the first page and those added
 *  above it. `hasEarlier`: the chat has messages before the first of them. From the last answer without `before`, null
 *  until one came: `linkedCards`, the cards the Chief's messages link anywhere in the chat, and `held`, each call in it
 *  that put a card on the waiting-for-OK hold. */
export type ChatPages = { messages: ChatMessage[]; hasEarlier: boolean; linkedCards: string[] | null; held: ChatMessage[] | null };

/** A tool call that hasn't got its result yet: the result is written into its message later. */
export const waitsForResult = (m: ChatMessage) => m.role === "tool" && !(m.tool && typeof m.tool === "object" && "result" in m.tool);

/** Where a change of the chat is asked from (`after`): the message before the oldest one held that can still change, else
 *  the last one. That is a tool call without its result, but not one of an answer before the chat's last one (the last
 *  run among the messages): a chat answers one message at a time, so that answer is done, and a call of its without a
 *  result (a stopped answer) never gets one. A call without a run can't say: it can change. Null: ask for the newest
 *  page, as on opening (nothing is held, or the first message held can still change). */
export function changesAfter(messages: readonly ChatMessage[]): string | null {
  let run: string | null | undefined;
  for (let i = messages.length - 1; i >= 0 && !run; i--) run = messages[i]!.runId;
  const oldest = messages.findIndex((m) => waitsForResult(m) && (!m.runId || !run || m.runId === run));
  const at = oldest < 0 ? messages.length : oldest;
  return at > 0 ? messages[at - 1]!.id : null;
}

/** Of a message held and the same message answered, the newer: the answer, unless it lacks a result the one held already
 *  has (it came as an event after the answer was read). */
const newer = (had: ChatMessage | undefined, got: ChatMessage) => (had && !waitsForResult(had) && waitsForResult(got) ? had : got);

/** The messages held, with an answer to `after` (the messages written after it, in order) in place: each answered message
 *  in place of the one with its id, or added after the others. A message held between two answered ones that the answer
 *  doesn't have is gone (deleted); one held after the last answered one came after the answer was read, and stays at the
 *  end. Without `after` among those held (the chat was opened anew meanwhile), what is held stays as it is. */
export function mergeAfter(held: ChatMessage[], after: string, got: readonly ChatMessage[]): ChatMessage[] {
  const at = held.findIndex((m) => m.id === after);
  // nothing new: the same list, so nothing draws again
  if (at < 0 || got.length === 0) return held;
  const answered = new Set(got.map((m) => m.id));
  const had = new Map(held.map((m) => [m.id, m]));
  let lastHeld = at;
  held.forEach((m, i) => { if (answered.has(m.id)) lastHeld = i; });
  return [...held.slice(0, at + 1), ...got.map((m) => newer(had.get(m.id), m)), ...held.slice(lastHeld + 1).filter((m) => !answered.has(m.id))];
}

/** The messages held, with the newest page in place, as on opening: the page, then those held that came after it was
 *  read (as events while it was asked for). The earlier pages held go: Show earlier messages asks for them again. */
export function withNewest(held: readonly ChatMessage[], page: ChatPage): ChatMessage[] {
  const got = new Set(page.messages.map((m) => m.id));
  const last = page.messages[page.messages.length - 1];
  const had = new Map(held.map((m) => [m.id, m]));
  return [...page.messages.map((m) => newer(had.get(m.id), m)), ...held.filter((m) => !got.has(m.id) && (!last || m.createdAt >= last.createdAt))];
}

/** The messages held, with the page written just before the first of them above them. */
export function withEarlier(held: readonly ChatMessage[], page: ChatPage): ChatMessage[] {
  const have = new Set(held.map((m) => m.id));
  return [...page.messages.filter((m) => !have.has(m.id)), ...held];
}

/** The last answer's list in place of the one held, unless it says the same: then the one held, so nothing draws again. */
export function same<T>(had: T[] | null, got: T[]): T[] {
  return had && had.length === got.length && JSON.stringify(had) === JSON.stringify(got) ? had : got;
}

/** One message in place of the one with its id, or added at the end (a live event). */
export function upsert(list: readonly ChatMessage[], m: ChatMessage): ChatMessage[] {
  const i = list.findIndex((x) => x.id === m.id);
  if (i < 0) return [...list, m];
  const next = list.slice();
  next[i] = m;
  return next;
}

/** The cards the Board tab marks (GA-298): those the Chief's messages link anywhere in the chat (the last answer's
 *  `linkedCards`), then those the messages held link that it doesn't have yet (written since, as events), each once. Without
 *  an answer yet, those the messages held link, as before GA-420. */
export function chatCards(linked: readonly string[] | null, messages: readonly ChatMessage[]): string[] {
  const own = linkedCards(messages.filter((m) => m.role !== "user" && m.role !== "tool" && m.role !== "system").map((m) => m.bodyMd ?? "").join("\n\n"));
  if (!linked) return own;
  const out = linked.slice();
  for (const id of own) if (!out.includes(id)) out.push(id);
  return out;
}

/** The tool messages lib/pending's heldCards reads for the cards on hold under their answer (GA-312): each call in the chat
 *  that put a card on hold (the last answer's `held`), in order, with the tool messages held in place of theirs or after
 *  them (written since, as events). Without an answer yet, the messages held, as before GA-420. */
export function chatHolds(held: readonly ChatMessage[] | null, messages: readonly ChatMessage[]): ChatMessage[] {
  if (!held) return messages.slice();
  const out = held.slice();
  const at = new Map(out.map((m, i) => [m.id, i]));
  for (const m of messages) {
    if (m.role !== "tool") continue;
    const i = at.get(m.id);
    if (i === undefined) { at.set(m.id, out.length); out.push(m); } else out[i] = m;
  }
  return out;
}

// ---------- the last chats opened ----------

/** The chats that keep their messages, the one opened longest ago first, for one workspace: `<host>#<epoch>` (lib/hosts); in
 *  the web app `<host>`, as a new session there keeps the chat (HT-150). */
const kept = { workspace: "", chats: new Map<string, ChatPages>() };

/** The kept chats of `workspace`: those of another workspace (or of the host before it went offline) are let go. */
function keptIn(workspace: string): Map<string, ChatPages> {
  if (kept.workspace !== workspace) {
    kept.workspace = workspace;
    kept.chats.clear();
  }
  return kept.chats;
}

/** What a chat of `workspace` keeps, or undefined; changes nothing. */
export function keptChat(workspace: string, id: string): ChatPages | undefined {
  return kept.workspace === workspace ? kept.chats.get(id) : undefined;
}

/** A chat opened in `workspace`: it is now the last one opened, and the chats of any other workspace are let go. */
export function openKept(workspace: string, id: string | null) {
  const chats = keptIn(workspace);
  const c = id === null ? undefined : chats.get(id);
  if (id !== null && c) {
    chats.delete(id);
    chats.set(id, c);
  }
}

/** What a chat holds now: in its place among the kept chats, or as the last one opened; past KEPT chats, the one opened
 *  longest ago is let go. */
export function keepChat(workspace: string, id: string, pages: ChatPages) {
  const chats = keptIn(workspace);
  chats.set(id, pages);
  while (chats.size > KEPT) chats.delete(chats.keys().next().value!);
}

/** The ids of the kept chats of `workspace`, the one opened longest ago first (tests). */
export const keptChats = (workspace: string): string[] => (kept.workspace === workspace ? [...kept.chats.keys()] : []);

/** No chat keeps its messages (tests). */
export function forgetKept() {
  kept.workspace = "";
  kept.chats.clear();
}
