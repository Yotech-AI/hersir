// HT-152 (design/pwa-2/README.md, *The chat* 9; Figma Giz-AI W1 to W3): what Waiting for you says on a phone, where it is a
// place of its own (components/phone/PhoneWaiting.tsx). Pure, so it is tested.
// - W1, the list: "3 things on PC" under its title, and a row per thing in the desktop's order (the oldest first, the cards
//   to review together where the oldest of them is): who and which card ("The Chief asks · HT-129"), how long ago on the
//   right ("5 min") and two lines of what it is.
// - W2, one thing open (#/waiting/<id>): Back, who in the top bar, and the thing as the chat's block.
// - W3, answered: back on the list, which drops it, with a line that says what was sent ("Sent to the Chief: Wait for QA.").
import type { PermissionAnswer, Waiting } from "../types";
import { waitingAsker } from "./asks";
import { permissionWhat } from "./phoneBlocks";
import { isChiefItem, waitBlocks, waitedFor } from "./waiting";

/** The head of a card in Review, on a phone. */
export const READY_FOR_YOUR_REVIEW = "Ready for your review";

/** Under the title: "3 things on PC", "1 thing on PC"; nothing waits: "Nothing waits for you on PC". `host`: the
 *  computer's name; without it, "your computer". */
export function thingsOn(n: number, host: string | null | undefined): string {
  const on = host?.trim() || "your computer";
  if (n <= 0) return `Nothing waits for you on ${on}`;
  return `${n} ${n === 1 ? "thing" : "things"} on ${on}`;
}

/** The list's order: the desktop's (waitBlocks), the oldest first and so the newest at the bottom, with the cards to review
 *  together where the oldest of them is; each thing its own row. */
export const listOrder = (list: readonly Waiting[]): Waiting[] => waitBlocks(list).flatMap((b) => b.items);

/** Who asks, for a row and the top bar of one thing open: "The Chief asks", "HT Coordinator asks", "Frontend asks" (a
 *  permission question's head without what it asks to do), "Ready for your review"; else the entry's own head ("The Chief
 *  waits for your OK", "shop-api has a card on hold"). */
export function whoOf(w: Pick<Waiting, "id" | "kind" | "title">): string {
  if (isChiefItem(w)) return waitingAsker(w.title);
  if (w.kind === "review") return READY_FOR_YOUR_REVIEW;
  if (w.kind === "permission") return w.title.replace(/ asks (?:to run a command|to use .+)$/, " asks");
  return w.title;
}

/** A row's first line: who, and the card it is about: "The Chief asks · HT-129". */
export const rowHead = (w: Pick<Waiting, "id" | "kind" | "title" | "card">): string => (w.card?.id ? `${whoOf(w)} · ${w.card.id}` : whoOf(w));

/** Markdown as one plain line: no marks, links as their words, every line break a space. Underscores stay: they are in
 *  names (run_for_me) far more often than they mark words. */
export function plainLine(md: string): string {
  return md
    .replace(/```[\s\S]*?```/g, (code) => code.replace(/```\w*/g, " "))
    .replace(/!\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1")
    .replace(/^\s{0,3}(?:#{1,6}\s+|>\s?|[-*+]\s+|\d+[.)]\s+)/gm, "")
    .replace(/(\*\*|\*|~~|`)(?=\S)([\s\S]*?\S)\1/g, "$2")
    .replace(/\s+/g, " ")
    .trim();
}

/** A command as one line, as written. */
const oneLine = (s: string): string => s.replace(/\s+/g, " ").trim();

/** What a thing is, in a row's two lines: the question, the command ("Run npm run build:web in HT-131's worktree?"), why
 *  a card is on hold, the commands to run, or a card's title. Commands stay as written. */
export function rowText(w: Pick<Waiting, "kind" | "text" | "commands" | "card" | "title">): string {
  if (w.kind === "review") return w.card?.title?.trim() || w.title;
  if (w.kind === "permission") {
    if (w.commands?.length) {
      const command = oneLine(permissionWhat(w));
      return w.card?.id ? `Run ${command} in ${w.card.id}'s worktree?` : `Run ${command}?`;
    }
    return plainLine(w.text ?? "") || w.title;
  }
  if (w.kind === "run_for_me") return plainLine(w.text ?? "") || oneLine((w.commands ?? []).join("; ")) || w.title;
  return plainLine(w.text ?? "") || w.card?.title?.trim() || w.title;
}

/** How long ago, on a row's right: "5 min", "1 h", "just now". */
export const rowAgo = (since: number, now = Date.now()): string => waitedFor(since, now);

/** One thing open, its first line: the card and when it was asked: "HT-129 · asked 5 min ago", "asked just now". */
export function askedLine(card: string | null | undefined, since: number, now = Date.now()): string {
  const ago = waitedFor(since, now);
  const when = ago === "just now" ? "asked just now" : `asked ${ago} ago`;
  return card ? `${card} · ${when}` : when;
}

/** Who an answer goes to, in a sentence: "the Chief", "HT Coordinator". */
const toWhom = (who: string): string => {
  const name = who.replace(/ asks$/, "");
  return name === "The Chief" ? "the Chief" : name;
};

/** With a full stop, unless it ends in one, a question mark or an exclamation mark. */
const sentence = (s: string): string => (/[.?!…]$/.test(s.trim()) ? s.trim() : `${s.trim()}.`);

/** W3: the line once a ready answer went: "Sent to the Chief: Wait for QA.". `who`: whoOf the thing. */
export const sentNote = (who: string, answer: string): string => `Sent to ${toWhom(who)}: ${sentence(answer)}`;

/** W3: the line once a permission question is answered, saying what happens: "Allowed: Frontend runs it once.". */
export function permissionNote(who: string, a: PermissionAnswer): string {
  const name = toWhom(who);
  if (a === "deny") return `Denied: ${name} goes on without it.`;
  if (a === "always") return `Always allowed: ${name} runs it and doesn't ask again.`;
  return `Allowed: ${name} runs it once.`;
}

/** One thing open that waits no longer and has no answer to show (a permission question, a card's entry). */
export const NO_LONGER_WAITS = "This no longer waits for you.";
