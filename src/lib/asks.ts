// HT-82: what an ask block (components/chat/AskBlock.tsx) reads: who asks, where a Coordinator's ask is under its answer in
// the main chat, and the one line it folds to once it no longer waits. Pure, so it is tested.
import { isHersirTool, toolName, type Group } from "./chat";
import { coordinatorName } from "./coordinators";
import type { AskQuestion, ChatAsk, ChatItem, ChatMessage } from "../types";

/** The head of the Chief's ask. */
export const CHIEF_ASKS = "The Chief asks";

/** Who asks, for an ask's head: "The Chief asks", "HT Coordinator asks". */
export const asksWho = (coordinatorKey?: string | null): string => (coordinatorKey ? `${coordinatorName(coordinatorKey)} asks` : CHIEF_ASKS);

/** Who asks with a message that asks something (`item`): a Coordinator ("HT Coordinator") in its own conversation, else the
 *  Chief. */
export const messageAsker = (m: Pick<ChatMessage, "authorName">): string =>
  m.authorName && / Coordinator$/.test(m.authorName.trim()) ? `${m.authorName.trim()} asks` : CHIEF_ASKS;

/** Who asks, for an entry of Waiting for you: its head says it ("HT's Coordinator asks", "HT's Coordinator asks for your OK"),
 *  and what the Chief asks is "The Chief asks". */
export function waitingAsker(title: string): string {
  const m = /^(.+?)'s Coordinator asks/.exec(title);
  return m ? asksWho(m[1]) : CHIEF_ASKS;
}

/** What a Coordinator's ask_you said it asked, from the copy of its call under its answer in the main chat (HT-81): the
 *  call's result names the ask (`item.id`). */
export type AskedCall = Pick<ChatItem, "id" | "title" | "kind" | "tasks" | "answers" | "recommended" | "questions">;

const ASK_TOOLS = ["ask_you", "start_chat"];

function parse(v: unknown): Record<string, unknown> | null {
  if (v && typeof v === "object" && !Array.isArray(v)) return v as Record<string, unknown>;
  if (typeof v !== "string") return null;
  try { const o: unknown = JSON.parse(v); return o && typeof o === "object" && !Array.isArray(o) ? (o as Record<string, unknown>) : null; } catch { return null; }
}

const texts = (v: unknown): string[] => (Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : []);

/** The ask an ask_you call of Hersir's made, when the message is such a call that ended well and its result names it; else
 *  null. */
export function askedCall(m: ChatMessage): AskedCall | null {
  const raw = m.toolName ?? "";
  if (m.role !== "tool" || !isHersirTool(raw) || !ASK_TOOLS.includes(toolName(raw))) return null;
  const t = (m.tool ?? {}) as { result?: unknown; isError?: boolean };
  if (t.result === undefined || t.isError) return null;
  const item = parse(parse(t.result)?.item);
  if (!item || typeof item.id !== "string" || !item.id) return null;
  return {
    id: item.id, title: typeof item.title === "string" ? item.title : "", kind: item.kind === "approval" ? "approval" : "question",
    tasks: texts(item.tasks), answers: texts(item.answers), recommended: typeof item.recommended === "number" ? item.recommended : null,
    ...(Array.isArray(item.questions) && item.questions.length > 0 ? { questions: item.questions as AskQuestion[] } : {}),
  };
}

/** The asks whose blocks are under the chat's last answer: its messages that ask something and, under a Coordinator's answer,
 *  the asks of its ask_you calls. None when the chat's last group isn't an answer. */
export function lastAnswerAsks(groups: readonly Group[]): string[] {
  const g = groups[groups.length - 1];
  if (!g || g.side !== "agent" || g.summary) return [];
  const ids: string[] = [];
  for (const m of g.items) {
    const id = m.item ? m.id : g.coordinator ? askedCall(m)?.id : undefined;
    if (id && !ids.includes(id)) ids.push(id);
  }
  return ids;
}

/** Where an ask stands: it waits for you, you answered it, you dismissed it, or the one who asked closed it. */
export type AskState = "waits" | "answered" | "dismissed" | "closed";

type Standing = Pick<ChatAsk, "waiting" | "answeredAt" | "dismissedAt" | "closed"> & { answer?: string | null };

export function askState(a: Standing): AskState {
  if (a.closed) return "closed";
  if (a.answer || a.answeredAt) return "answered";
  if (a.dismissedAt) return "dismissed";
  return a.waiting ? "waits" : "dismissed";
}

/** The one line a block folds to: "You answered: Postgres", "You dismissed it", "Closed by HT Coordinator: It merged". */
export function foldLine(a: Standing): string {
  switch (askState(a)) {
    case "closed": return `Closed by ${a.closed!.by}: ${a.closed!.reason}`;
    case "answered": return a.answer ? `You answered: ${a.answer}` : "You answered it";
    case "dismissed": return "You dismissed it";
    default: return "";
  }
}

/** The ready answer `at` (0 for the first) is the asker's pick (`recommended`, 1 for the first). */
export const isPick = (recommended: number | null | undefined, at: number): boolean => recommended === at + 1;

/** The last row of an ask block: your next message answers it. */
export const TYPE_OWN = "Type your own answer";

/** The event that puts the cursor in the chat's text box (ChatThread listens). */
export const FOCUS_BOX_EVENT = "hersir:focus-chat-box";

/** Chief questions: an ask's questions: its own, or for a plain ask one question of its answers and its pick. */
export function questionsOf(a: Pick<ChatAsk, "answers" | "recommended" | "questions">): AskQuestion[] {
  if (a.questions?.length) return a.questions;
  return [{ question: "", answers: (a.answers ?? []).map((label) => ({ label })), recommended: a.recommended ?? null, multiple: false }];
}

/** Chief questions: what your picks send (`picks`: per question, the numbers of the answers picked), which is what the Chief
 *  hears. One question: the labels picked, in the answers' order, joined by ", " (as Claude Code sends several picks). Several:
 *  a line each, the question and then its answer. */
export function answerText(qs: readonly AskQuestion[], picks: readonly (readonly number[])[]): string {
  const said = (q: AskQuestion, p: readonly number[]) => [...p].sort((x, y) => x - y).map((n) => q.answers[n]?.label).filter(Boolean).join(", ");
  if (qs.length === 1) return said(qs[0]!, picks[0] ?? []);
  return qs.map((q, i) => `${q.question}${/[?:.!]$/.test(q.question) ? "" : ":"} ${said(q, picks[i] ?? [])}`).join("\n");
}

/** Chief questions: whether one click on a ready answer answers the ask: not with several picks or several questions, where
 *  it would send one label (the bar above the text box, a phone's block). */
export const oneClick = (a: Pick<ChatAsk, "questions">): boolean => !a.questions || (a.questions.length === 1 && !a.questions[0]!.multiple);

/** Chief questions: whether your answer (`given`, the first line of the message that answered) picked answer `n` of `q`. */
export function pickedIn(given: string | null | undefined, q: AskQuestion, n: number): boolean {
  const label = q.answers[n]?.label;
  if (!given || !label) return false;
  return q.multiple ? given.split(", ").includes(label) : given === label;
}
