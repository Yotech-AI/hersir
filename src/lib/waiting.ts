// HT-7: what the Chief asks you in the main chat that still waits for you (waiting_items): the bar above the chat's text
// box reads it here. The fetches only chain `then` and `catch` on their reads, so a kept answer shows
// at once (peekFetch in lib/share.ts).
// HT-12: everything that waits for you (waiting()), the blocks under Waiting for you at the end of the main chat, and what
// their buttons read.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { mainChat, waiting, waitingItems } from "../api";
import { useData } from "./useData";
import type { ChatItem, Waiting } from "../types";

/** What waits, the newest first; nothing from a computer whose Hersir is older than HT-7, which has no such items. */
const waits = (): Promise<ChatItem[]> => waitingItems().catch(() => []);

/** What the Chief asks that waits for you; null until it is known. `on` false: not asked for. */
export function useWaitingItems(on = true): ChatItem[] | null {
  return useData(() => (on ? waits() : Promise.resolve([] as ChatItem[])), [on]).data;
}

/** HT-45: an item the next message answers. `coordinator`: a project's Coordinator asked it in its own thread, and Waiting for
 *  you lists it in the chat you write in: sendChat sends the answer to the Coordinator's thread, where it starts its next
 *  turn, and the Coordinator's answer comes into this chat by itself. */
export type Asked = ChatItem & { coordinator?: boolean };

/** HT-45: what the next message in the chat `threadId` answers, for #/chat?item=<id> (`item`): what the Chief asked in this
 *  chat (`chief`, waitingItems), or what a project's Coordinator asked in its own thread, which waitingItems leaves out and
 *  Waiting for you (`waits`, waiting()) lists with its project; its head ("HT's Coordinator asks") is its title. Null when it
 *  waits no longer, was asked in another chat, or while what the Chief asked isn't known yet. */
export function answeringItem(item: string | undefined, threadId: string | null, chief: ChatItem[] | null, waits: Waiting[] | null): Asked | null {
  if (!item || !threadId || !chief) return null;
  const own = chief.find((i) => i.id === item);
  if (own) return own.threadId === threadId ? own : null;
  const w = waits?.find((x) => x.id === item && isChiefItem(x));
  if (!w) return null;
  return { id: w.id, threadId, kind: w.kind === "approval" ? "approval" : "question", title: w.title, taskIds: [], tasks: w.card ? [w.card.id] : [],
    answers: w.answers ?? [], waiting: true, bodyMd: w.text ?? "", createdAt: w.since, coordinator: true };
}

/** HT-45: whether `itemId`, a question or approval under Waiting for you, is a Coordinator's (asked in its own thread): one
 *  that isn't among what the Chief asked (`chief`, waitingItems). False while that isn't known. */
export const fromCoordinator = (itemId: string, chief: ChatItem[] | null): boolean => !!chief && !chief.some((i) => i.id === itemId);

/** The chat an address shows: the one it names (`id`), or for #/chat?item=<id> the chat that was asked in, else (it waits no
 *  longer) the one with the Chief. HT-45: what a Coordinator asked in its own thread isn't among the Chief's (waitingItems),
 *  so its address shows the one with the Chief, where Waiting for you lists it and the next message answers it. Until that
 *  is known, what showed before stays, with what you typed there; `finding`: nothing showed before. */
export function useItemChat(id: string | undefined, item: string | undefined): { id?: string; finding: boolean } {
  const asked = !id && item ? item : null;
  const { data, error } = useData(() => (asked
    ? waits().then((items) => items.find((i) => i.id === asked)?.threadId ?? mainChat().then((c) => c.id)).then((chat) => ({ asked, chat }))
    : Promise.resolve(null)), [asked]);
  const before = useRef<{ id?: string } | null>(null);
  const at = !asked ? { id } : data?.asked === asked ? { id: data.chat } : before.current;
  before.current = at;
  return { id: at?.id, finding: !at && !error };
}

// ---------- HT-12: Waiting for you at the end of the main chat ----------

/** Everything that waits for you (`waiting()`), the oldest first; nothing from a computer whose Hersir is older than HT-12.
 *  Null until it is known. `on` false: not asked for. */
export function useWaiting(on = true): Waiting[] | null {
  return useData(() => (on ? waiting().catch(() => [] as Waiting[]) : Promise.resolve([] as Waiting[])), [on]).data;
}

const CARD_KINDS: readonly string[] = ["run_for_me", "hold", "review", "deploy"];

/** The card id of a card's entry (its id is `<kind>:<card id>`); null for the others. */
export function cardIdOf(w: Pick<Waiting, "id" | "kind">): string | null {
  if (!CARD_KINDS.includes(w.kind)) return null;
  const at = w.id.indexOf(":");
  return at < 0 ? null : w.id.slice(at + 1) || null;
}

/** The pending action of a call that waits for Approve (its id is `call:<pending action id>`); null for the others. */
export function callIdOf(w: Pick<Waiting, "id">): string | null {
  return w.id.startsWith("call:") ? w.id.slice(5) || null : null;
}

/** HT-19: the run and question of an agent run's question (its id is `permission:<run id>:<request id>`); null for the
 *  others. A run id has no colon; the request id is the rest. */
export function permissionOf(w: Pick<Waiting, "id" | "kind">): { runId: string; requestId: string } | null {
  if (w.kind !== "permission" || !w.id.startsWith("permission:")) return null;
  const rest = w.id.slice("permission:".length);
  const at = rest.indexOf(":");
  if (at <= 0 || at === rest.length - 1) return null;
  return { runId: rest.slice(0, at), requestId: rest.slice(at + 1) };
}

/** A Chief item (question or approval) answered with a message, as HT-7's: not a call that waits. */
export const isChiefItem = (w: Pick<Waiting, "id" | "kind">): boolean => (w.kind === "question" || w.kind === "approval") && !callIdOf(w);

/** The pill above the text box: "3 waiting for you". */
export const waitingCount = (n: number): string => `${n} waiting for you`;

/** And where you are in them: "1 of 3". */
export const waitingStep = (at: number, n: number): string => `${Math.min(n, Math.max(1, at + 1))} of ${n}`;

/** The step after `at` (by `by`, 1 or -1), within the `n` blocks. */
export const nextStep = (at: number, by: number, n: number): number => (n <= 0 ? 0 : Math.min(n - 1, Math.max(0, at + by)));

/** A card to review or deploy: "API-41 · QA passed · 38 min" (QA's verdict when it has one, how long it has waited). */
export function reviewLine(w: Pick<Waiting, "card" | "pullRequest" | "since">, now = Date.now()): string {
  const qa = w.pullRequest?.qa === "passed" ? "QA passed" : w.pullRequest?.qa === "failed" ? "QA failed" : null;
  return [w.card?.id, qa, waitedFor(w.since, now)].filter(Boolean).join(" · ");
}

/** How long something has waited: "just now", "38 min", "3 h", "2 days". */
export function waitedFor(since: number, now = Date.now()): string {
  const m = Math.floor(Math.max(0, now - since) / 60_000);
  if (m < 1) return "just now";
  if (m < 60) return `${m} min`;
  const h = Math.floor(m / 60);
  if (h < 24) return `${h} h`;
  const d = Math.floor(h / 24);
  return d === 1 ? "1 day" : `${d} days`;
}

/** A pull request's line: "#212 · +182 −40 · 6 files". */
export function pullLine(p: NonNullable<Waiting["pullRequest"]>): string {
  return `#${p.number} · +${p.added} −${p.removed} · ${p.files === 1 ? "1 file" : `${p.files} files`}`;
}

/** The quiet line under the commands of Run this for me. */
export const runForMeNote = (commands: readonly string[]): string =>
  commands.some((c) => /(^|[\s;&|(])sudo\s/.test(c)) ? "Agents can't run sudo. Hersir never runs it for you." : "Hersir never runs it for you.";

/** The attribute with a block's place in the list (0: the oldest), which up and down above the text box scroll to. */
export const blockAttr = "data-waiting";

// ---------- HT-62: Hide for later ----------
// A block hidden for later leaves the end of the chat and still counts in the pill. Kept on this computer in localStorage
// (hersir.waiting.hidden) as the item's id with its `since`, so a new item with the same id (the same card again) shows.
// An entry is dropped once its item no longer waits. localStorage is read inside try/catch: the tests run in Node.

export const HIDDEN_KEY = "hersir.waiting.hidden";

/** A hidden block: the item's id and when it started to wait. */
export type HiddenWait = { id: string; since: number };

/** The hidden blocks in what localStorage keeps; nothing kept, or something unreadable, is none. */
export function hiddenOf(kept: string | null): HiddenWait[] {
  try {
    const list: unknown = JSON.parse(kept ?? "[]");
    if (!Array.isArray(list)) return [];
    return list.filter((h): h is HiddenWait => !!h && typeof h === "object" && typeof (h as HiddenWait).id === "string"
      && typeof (h as HiddenWait).since === "number");
  } catch { return []; }
}

/** Whether `w` is hidden in `hidden`: the same id and the same `since`. */
export const isHidden = (w: Pick<Waiting, "id" | "since">, hidden: readonly HiddenWait[]): boolean =>
  hidden.some((h) => h.id === w.id && h.since === w.since);

/** Of `hidden`, the ones that still wait in `waits`. */
export const stillHidden = (hidden: readonly HiddenWait[], waits: readonly Pick<Waiting, "id" | "since">[]): HiddenWait[] =>
  hidden.filter((h) => waits.some((w) => w.id === h.id && w.since === h.since));

/** The pill's button while some are hidden: "Show 2 hidden". */
export const showHidden = (n: number): string => `Show ${n} hidden`;

function readHidden(): HiddenWait[] { try { return hiddenOf(localStorage.getItem(HIDDEN_KEY)); } catch { return []; } }
function keepHidden(list: readonly HiddenWait[]) {
  try {
    if (list.length) localStorage.setItem(HIDDEN_KEY, JSON.stringify(list)); else localStorage.removeItem(HIDDEN_KEY);
  } catch { /* private mode */ }
}

/** The blocks hidden for later, of `waits` (null: not known yet, so nothing is dropped). `hide` and `show` keep the list;
 *  `show` with no ids shows them all and answers the ids it showed. */
export function useHiddenWaits(waits: readonly Waiting[] | null): {
  hidden: HiddenWait[]; hide: (w: Pick<Waiting, "id" | "since">) => void; show: (ids?: readonly string[]) => string[];
} {
  const [hidden, setHidden] = useState<HiddenWait[]>(readHidden);
  const now = useRef(hidden);
  now.current = hidden;
  const put = useCallback((next: HiddenWait[]) => { now.current = next; setHidden(next); keepHidden(next); }, []);
  // what no longer waits is dropped, so a hidden list doesn't grow for ever
  useEffect(() => {
    if (!waits) return;
    const kept = stillHidden(now.current, waits);
    if (kept.length !== now.current.length) put(kept);
  }, [waits, put]);
  const hide = useCallback((w: Pick<Waiting, "id" | "since">) => {
    if (isHidden(w, now.current)) return;
    put([...now.current, { id: w.id, since: w.since }]);
  }, [put]);
  const show = useCallback((ids?: readonly string[]) => {
    const shown = now.current.filter((h) => !ids || ids.includes(h.id));
    if (shown.length) put(now.current.filter((h) => !shown.includes(h)));
    return shown.map((h) => h.id);
  }, [put]);
  return useMemo(() => ({ hidden, hide, show }), [hidden, hide, show]);
}
