// The labels of the Chief's chats and of what it asks (HT-13: from lib/inbox.ts, which went with the Inbox).
type Chat = { kind?: string | null; waiting?: boolean; pendingActions?: number };

/** GA-102: calls of the Chief's wait for your approval in the chat (it couldn't make them after a tool from outside Hersir). */
export function hasPending(t: Chat): boolean {
  return (t.pendingActions ?? 0) > 0;
}

/** Whether a chat waits for you: one the Chief started that you haven't answered or dismissed, or one with calls of the
 *  Chief's that wait for your approval, whoever started it. */
export function chatWaits(t: Chat): boolean {
  return (!!t.kind && !!t.waiting) || hasPending(t);
}

/** HT-7: the label of what the Chief asks in the main chat. */
export const askLabel = (i: { kind: string }): string => (i.kind === "approval" ? "Approval" : "Question");

/** "Approval" while calls of the Chief's wait for your approval in the chat; else "Question" or "Approval" while a chat the
 *  Chief started waits for you, "Chief" after; nothing for your own chats. */
export function chatLabel(t: Chat): string | null {
  if (hasPending(t)) return "Approval";
  if (!t.kind) return null;
  if (!t.waiting) return "Chief";
  return t.kind === "approval" ? "Approval" : "Question";
}

/** What the label says when you point at it. */
export function chatLabelTitle(t: Chat): string {
  const n = t.pendingActions ?? 0;
  if (n > 0) return n === 1 ? "A call of the Chief's waits for your approval here" : `${n} calls of the Chief's wait for your approval here`;
  return t.waiting ? "The Chief asks you this" : "The Chief started this chat";
}
