// HT-82, HT-151: what an ask's block works with, the desktop's (AskBlock.tsx) and the phone's (phone/PhoneBlocks.tsx) alike:
// the ask as it is now (chatItem, read again when the chat changes), whether it still waits, and its three actions: send a
// ready answer, type your own (#/chat?item=<id>, with the cursor in the text box) and dismiss it. Each block draws them in
// its own look; what they send is the same.
import { createContext, useContext, useState } from "react";
import { chatItem, dismissItem, mainChat, sendChat } from "../../api";
import { go } from "../../router";
import { askState, FOCUS_BOX_EVENT } from "../../lib/asks";
import { blockAttr } from "../../lib/waiting";
import { useData } from "../../lib/useData";
import { usePending, type Pending } from "../../lib/usePending";
import type { ChatAsk, ChatItem } from "../../types";

/** What the chat around a block gives it: `onAnswer` sends a ready answer as the answer to the ask (the main chat's, which
 *  follows the answer); without it the block sends it in the chat with the Chief itself. `place`: the place of an ask under
 *  the chat's last answer among the blocks the pill above the text box steps through, and whether the pill is at it. */
export type AskPlaces = {
  onAnswer?: (itemId: string, text: string) => Promise<void>;
  place?: (itemId: string) => { at: number; current: boolean } | undefined;
  /** The ask the sheet above the text box holds: in the chat it is one line. */
  docked?: (itemId: string) => boolean;
};
export const AskContext = createContext<AskPlaces>({});

/** A ready answer, sent in the chat with the Chief as the answer to the ask `id` (a Coordinator's goes on to its own thread).
 *  HT-152: Waiting for you on a phone sends it so too. */
export const sendAnswer = (id: string, text: string) => mainChat().then((c) => sendChat(c.id, text, null, [], id)).then(() => undefined);

/** What a block knows of its ask before chatItem answers: what the message, the call or the entry of Waiting for you said. */
export type AskSeed = Partial<Pick<ChatAsk, "title" | "taskIds" | "tasks" | "answers" | "recommended" | "waiting" | "answeredAt" | "dismissedAt" | "closed" | "questions">>
  & { kind: ChatAsk["kind"] };

type Read = Partial<ChatItem>;

/** Where an ask stands: what foldLine and askState read. */
export type AskStanding = { waiting: boolean; answeredAt?: number | null; dismissedAt?: number | null; closed?: ChatItem["closed"]; answer?: string | null };

/** `id`: the ask's (its message's). `seed`: what the block was given. `text`: its text (Markdown); without it, the ask's
 *  own. `at`, `current`: under Waiting for you, its place (blockAttr) and whether the pill is at it; without, the chat's
 *  (AskContext's `place`). */
export function useAsk({ id, seed, text, at, current }: { id: string; seed: AskSeed; text?: string; at?: number; current?: boolean }) {
  const ctx = useContext(AskContext);
  const placed = at === undefined ? ctx.place?.(id) : { at, current: !!current };
  // its state as it is now; until it is read (or from a Hersir older than HT-81), what the block was given
  const { data } = useData<Read | null>(() => chatItem(id).catch(() => null), [id]);
  const a: Read & AskSeed = { ...seed, ...(data ?? {}) };
  const state: AskStanding = data ? { waiting: !!data.waiting, answeredAt: data.answeredAt, dismissedAt: data.dismissedAt, closed: data.closed, answer: data.answer }
    : { waiting: seed.waiting !== false, answeredAt: seed.answeredAt, dismissedAt: seed.dismissedAt, closed: seed.closed };
  const waits = askState(state) === "waits";
  const [err, setErr] = useState<string | null>(null);
  // a button spins from its click until the ask no longer waits (or the send failed, or 30 s after it returned)
  const pending: Pending<string> = usePending<string>((_, v) => v !== undefined && !waits, id);
  const fail = (e: unknown) => setErr(String(e).replace(/^Error:\s*/, ""));
  const answers = a.answers ?? [];
  const body = text ?? a.bodyMd ?? "";

  /** Sends `text` as the answer; `key` is what spins until it is in (Chief questions: the picks, as answerText words them). */
  const answer = (key: string, text: string) => {
    if (!waits || pending.busy) return;
    setErr(null);
    pending.act(key, () => (ctx.onAnswer ?? sendAnswer)(id, text).then(() => true), fail);
  };
  /** Sends ready answer `n`. */
  const send = (n: number) => { if (answers[n] !== undefined) answer(`row:${n}`, answers[n]); };
  /** Type your own answer: the next message answers it, with the cursor in the text box. */
  const own = () => {
    go({ page: "chat", item: id });
    window.dispatchEvent(new CustomEvent(FOCUS_BOX_EVENT, { detail: id }));
  };
  const dismiss = () => { setErr(null); pending.act("dismiss", () => dismissItem(id).then(() => true), fail); };
  /** The attribute up and down above the text box find the block by. */
  const attr = placed ? { [blockAttr]: placed.at } : {};

  return { a, state, waits, err, pending, answers, body, answer, send, own, dismiss, placed, attr };
}
