// HT-14: no New task form. The Chief makes cards (its create_task tool); "Ask the Chief for a card" on a project's tasks and
// on its page opens the chat with the project named in the text box (`@<project key> `), the cursor after it. The text waits
// here until the chat's text box takes it when it is drawn (ChatThread's Composer).
import { go } from "../router";

export const ASK_CHIEF_FOR_CARD = "Ask the Chief for a card";

let typed: string | null = null;

/** What the chat's text box starts with: `@KADE ` for project KADE, nothing without a project. */
export const askChiefText = (projectKey?: string | null) => (projectKey ? `@${projectKey} ` : "");

/** Opens the chat you write in with `@<project key> ` typed (no project: the chat as it is). */
export function askChiefForCard(projectKey?: string | null) {
  const text = askChiefText(projectKey);
  typed = text || null;
  go({ page: "chat" });
}

/** The text waiting for the chat's text box, if any; it stays until `clearTyped`. */
export const peekTyped = (): string | null => typed;
/** The text box took it: the next chat opens empty again. */
export function clearTyped() { typed = null; }
