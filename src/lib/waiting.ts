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
    answers: w.answers ?? [], waiting: true, bodyMd: w.text ?? "", createdAt: w.since, answer: null, closed: null,
    recommended: w.recommended ?? null, ...(w.questions ? { questions: w.questions } : {}), coordinator: true };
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
  return useWaitingRead(on).list;
}

/** HT-62: what useWaiting shows (`list`), and the list as last read (`read`): null until a read succeeded, and while the
 *  last one failed (refused, or a Hersir older than HT-12), so a failed read never counts as nothing waiting. */
export function useWaitingRead(on = true): { list: Waiting[] | null; read: Waiting[] | null } {
  const { data, error } = useData(() => (on ? waiting() : Promise.resolve([] as Waiting[])), [on]);
  return useMemo(() => ({ list: error ? [] : data, read: error ? null : data }), [data, error]);
}

const CARD_KINDS: readonly string[] = ["run_for_me", "hold", "review"];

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

/** Jeffrey's boss: on a computer what waits floats in the chat's bottom right corner, 16 from the edge. Its width: the room
 *  beside the chat's column (`col` wide, in a pane `pane` wide), which keeps it 8 from the column's text (24 inside the
 *  column), up to 360. Null below 300: it starts folded to its head, and covers the chat once you open it. */
export const cornerWidth = (pane: number, col: number): number | null => {
  const room = Math.floor((pane - col) / 2);
  return room >= 300 ? Math.min(360, room) : null;
};

/** HT-17: a question whether a tool may run that holds up an answer of the Chief's or a Coordinator's ("Waiting for your OK
 *  below"): the sheet above the text box takes it before any ask. An agent run's is about its card. */
export const holdsAnswer = (w: Pick<Waiting, "kind" | "card">): boolean => w.kind === "permission" && !w.card;

/** And where you are in them: "1 of 3". */
export const waitingStep = (at: number, n: number): string => `${Math.min(n, Math.max(1, at + 1))} of ${n}`;

/** The step after `at` (by `by`, 1 or -1), within the `n` blocks. */
export const nextStep = (at: number, by: number, n: number): number => (n <= 0 ? 0 : Math.min(n - 1, Math.max(0, at + by)));

/** A card to review: "API-41 · QA passed · 38 min" (QA's verdict when it has one, how long it has waited). */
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

/** HT-70: a card's chip under a block: "HT-55 · The Chief chat shows no reply" (its title is cut short by the layout),
 *  or its identifier alone when the title isn't known. */
export const cardChip = (c: { id: string; title: string }): string => (c.title.trim() ? `${c.id} · ${c.title.trim()}` : c.id);

/** HT-70: a pull request's link under a block: "Pull request #316". */
export const pullLink = (n: number): string => `Pull request #${n}`;

/** HT-70: where a pull request opens, for its link's tooltip: "Open pull request #316 on GitHub". */
export const pullLinkTitle = (n: number, provider: string): string => `Open pull request #${n} on ${provider === "bitbucket" ? "Bitbucket" : "GitHub"}`;

/** The quiet line under the commands of Run this for me. */
export const runForMeNote = (commands: readonly string[]): string =>
  commands.some((c) => /(^|[\s;&|(])sudo\s/.test(c)) ? "Agents can't run sudo. Hersir never runs it for you." : "Hersir never runs it for you.";

/** The attribute with a block's place in the list (0: the oldest), which up and down above the text box scroll to. */
export const blockAttr = "data-waiting";

// ---------- HT-62: Hide for later ----------
// A block hidden for later leaves the end of the chat and still counts in the pill. Kept on this computer in localStorage
// (hersir.waiting.hidden) as the item's id with its `since`, so a new item with the same id (the same card on hold again)
// shows. A card to review is matched by its id alone: its `since` is the card's last change, which a comment or a
// label moves while it still waits; it leaves the list once the card leaves Review (or its pull request is merged or closed). An entry is dropped once its
// item no longer waits, and only after a read that succeeded. An entry hidden on another computer's workspace carries that
// computer (`host`), and is shown and dropped only there. localStorage is read inside try/catch: the tests run in Node.

export const HIDDEN_KEY = "hersir.waiting.hidden";

/** A hidden block: the item's id, when it started to wait, and the computer whose workspace it is on (none: this one). */
export type HiddenWait = { id: string; since: number; host?: string };

/** The hidden blocks in what localStorage keeps; nothing kept, or something unreadable, is none. */
export function hiddenOf(kept: string | null): HiddenWait[] {
  try {
    const list: unknown = JSON.parse(kept ?? "[]");
    if (!Array.isArray(list)) return [];
    return list.filter((h): h is HiddenWait => !!h && typeof h === "object" && typeof (h as HiddenWait).id === "string"
      && typeof (h as HiddenWait).since === "number")
      .map((h) => (typeof h.host === "string" && h.host ? { id: h.id, since: h.since, host: h.host } : { id: h.id, since: h.since }));
  } catch { return []; }
}

/** A card to review: its `since` moves with every change to the card, so its id alone says it is the same. */
const byIdAlone = (id: string): boolean => id.startsWith("review:");

/** Whether the hidden entry `h` is the item `w`: the same id and, but for a card to review, the same `since`. */
const same = (h: HiddenWait, w: Pick<Waiting, "id" | "since">): boolean => h.id === w.id && (h.since === w.since || byIdAlone(w.id));

/** Whether `w` is hidden in `hidden`. */
export const isHidden = (w: Pick<Waiting, "id" | "since">, hidden: readonly HiddenWait[]): boolean => hidden.some((h) => same(h, w));

/** Of `hidden`, the ones that still wait in `waits`. */
export const stillHidden = (hidden: readonly HiddenWait[], waits: readonly Pick<Waiting, "id" | "since">[]): HiddenWait[] =>
  hidden.filter((h) => waits.some((w) => same(h, w)));

/** The pill's button while some are hidden: "Show 2 hidden". */
export const showHidden = (n: number): string => `Show ${n} hidden`;

function readHidden(): HiddenWait[] { try { return hiddenOf(localStorage.getItem(HIDDEN_KEY)); } catch { return []; } }
function keepHidden(list: readonly HiddenWait[]) {
  try {
    if (list.length) localStorage.setItem(HIDDEN_KEY, JSON.stringify(list)); else localStorage.removeItem(HIDDEN_KEY);
  } catch { /* private mode */ }
}

/** The blocks hidden for later on the workspace of `host` (null: this computer's), of `waits`: the list as last read, null
 *  while it isn't known or the last read failed, so nothing is dropped then. `hide` and `show` keep the list; `show` with no
 *  ids shows them all and answers the ids it showed. Entries of other workspaces are kept as they are. */
export function useHiddenWaits(waits: readonly Waiting[] | null, host: string | null = null): {
  hidden: HiddenWait[]; hide: (w: Pick<Waiting, "id" | "since">) => void; show: (ids?: readonly string[]) => string[];
} {
  const here = useCallback((h: HiddenWait) => (h.host ?? null) === host, [host]);
  const [all, setAll] = useState<HiddenWait[]>(readHidden);
  const now = useRef(all);
  now.current = all;
  const put = useCallback((next: HiddenWait[]) => { now.current = next; setAll(next); keepHidden(next); }, []);
  // what no longer waits on this workspace is dropped, so a hidden list doesn't grow for ever
  useEffect(() => {
    if (!waits) return;
    const kept = now.current.filter((h) => !here(h) || waits.some((w) => same(h, w)));
    if (kept.length !== now.current.length) put(kept);
  }, [waits, here, put]);
  const hide = useCallback((w: Pick<Waiting, "id" | "since">) => {
    if (isHidden(w, now.current.filter(here))) return;
    put([...now.current, host ? { id: w.id, since: w.since, host } : { id: w.id, since: w.since }]);
  }, [here, host, put]);
  const show = useCallback((ids?: readonly string[]) => {
    const shown = now.current.filter((h) => here(h) && (!ids || ids.includes(h.id)));
    if (shown.length) put(now.current.filter((h) => !shown.includes(h)));
    return shown.map((h) => h.id);
  }, [here, put]);
  const hidden = useMemo(() => all.filter(here), [all, here]);
  return useMemo(() => ({ hidden, hide, show }), [hidden, hide, show]);
}

// ---------- HT-84: the cards to review as one block ----------
// Every `review` entry (a card in Review, HT-83) shows in one block, "Ready for review", where the oldest of them would be,
// with a row per card, the oldest first. Up and down step to the block once; the pill still counts each card. Hide for
// later on the block hides each of its cards; a card that reaches Review later shows the block again, with all its cards.

/** A block under Waiting for you: one entry, or the cards to review (`reviews`, the oldest first). `id`: the entry's id,
 *  or REVIEWS_BLOCK. */
export type WaitBlock = { id: string; items: Waiting[]; reviews: boolean };

/** The id of the block of the cards to review. */
export const REVIEWS_BLOCK = "reviews";

/** The blocks of `list` (the oldest first): each entry on its own, but the `review` entries together in one block, where
 *  the oldest of them is. */
export function waitBlocks(list: readonly Waiting[]): WaitBlock[] {
  const out: WaitBlock[] = [];
  let reviews: WaitBlock | null = null;
  for (const w of list) {
    if (w.kind !== "review") { out.push({ id: w.id, items: [w], reviews: false }); continue; }
    if (reviews) { reviews.items.push(w); continue; }
    reviews = { id: REVIEWS_BLOCK, items: [w], reviews: true };
    out.push(reviews);
  }
  return out;
}

/** The place of the block that holds the entry `itemId` in `blocks`, or -1. */
export const blockOf = (blocks: readonly WaitBlock[], itemId: string): number => blocks.findIndex((b) => b.items.some((w) => w.id === itemId));

/** Of `waits`, the ones that show: those not hidden for later, and the cards to review all together, as one block, while
 *  any of them isn't hidden (a card that reached Review since shows the block again, with all its cards). */
export function shownOf(waits: readonly Waiting[], hidden: readonly HiddenWait[]): Waiting[] {
  const reviewShows = waits.some((w) => w.kind === "review" && !isHidden(w, hidden));
  return waits.filter((w) => (w.kind === "review" ? reviewShows : !isHidden(w, hidden)));
}

/** The head of the block of the cards to review. */
export const READY_FOR_REVIEW = "Ready for review";

/** Quieter beside it: "3 cards", "1 card". */
export const cardCount = (n: number): string => `${n} ${n === 1 ? "card" : "cards"}`;

/** A card to review without a pull request says so in its row. */
export const NO_PULL_REQUEST = "No pull request";

/** Why Merge is off for a row, for its title: conflicts with the base, or failed checks; null when it may merge. */
export function mergeOff(r: { conflicts?: boolean | null; checks?: string | null; state?: string }): string | null {
  if (r.conflicts === true) return "It has conflicts with its base: send it back, or fix them first";
  if (r.checks === "failed" && (r.state === undefined || r.state === "open" || r.state === "draft")) return "Its checks failed: send it back, or fix them first";
  return null;
}

/** Bitbucket's row has this in Merge's place: Hersir merges on GitHub only. */
export const OPEN_ON_BITBUCKET = "Open on Bitbucket";
