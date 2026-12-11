// HT-7: what the Chief asks you in the main chat that still waits for you (waiting_items): the Inbox, its count and the bar
// above the chat's text box read it here. The fetches only chain `then` and `catch` on their reads, so a kept answer shows
// at once (peekFetch in lib/share.ts).
import { useRef } from "react";
import { mainChat, waitingItems } from "../api";
import { useData } from "./useData";
import type { ChatItem } from "../types";

/** What waits, the newest first; nothing from a computer whose Hersir is older than HT-7, which has no such items. */
const waits = (): Promise<ChatItem[]> => waitingItems().catch(() => []);

/** What the Chief asks that waits for you; null until it is known. `on` false: not asked for. */
export function useWaitingItems(on = true): ChatItem[] | null {
  return useData(() => (on ? waits() : Promise.resolve([] as ChatItem[])), [on]).data;
}

/** The chat an address shows: the one it names (`id`), or for #/chat?item=<id> the chat that was asked in, else (it waits no
 *  longer) the one with the Chief. Until that is known, what showed before stays, with what you typed there; `finding`:
 *  nothing showed before. */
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
