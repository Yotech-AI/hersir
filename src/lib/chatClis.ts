// HT-106: the coding CLIs the chat's pills offer (the Chief's, the Coordinators', a Coordinator's own and a project's), each
// with why it isn't a choice (`chatReason`): its kind can't run the chat, what the backend found, or you aren't signed in.
// chat_clis has no `login` (the plan's contract gives it to CliStatus only), so list_clis is asked for it right after: a
// "signed in" chat_clis just heard is kept then; a "not signed in" is asked again, as Check again does.
import { chatClis, listClis } from "../api";
import type { ChatCli, CliStatus } from "../types";
import { chatReason } from "./clis";

/** The CLIs with each one's reason in `problem` (null: a choice), signed in or not as `status` says. */
export function withReasons(clis: readonly ChatCli[], status: readonly CliStatus[] | null): ChatCli[] {
  return clis.map((c) => ({ ...c, problem: chatReason(c, status?.find((s) => s.id === c.id)?.login) }));
}

/** chat_clis with the reasons; whether you are signed in counts when list_clis answers. */
export async function loadChatClis(): Promise<ChatCli[]> {
  const clis = await chatClis();
  let status: CliStatus[] | null = null;
  try {
    const got = await listClis();
    status = Array.isArray(got) ? got : null;
  } catch {
    status = null;
  }
  return withReasons(Array.isArray(clis) ? clis : [], status);
}

