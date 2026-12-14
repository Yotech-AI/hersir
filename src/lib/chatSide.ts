// The Chief Chat's side island and its tool strip (GA-296; design/islands-chat/README.md): what each chat has open beside
// it, kept while Hersir runs (the Chat page unmounts when you leave it).
// - A tab has a kind (Terminal, Editor, Board, Card), and an id within its kind: a terminal's id; a card's id in upper case
//   (GA-297); since GA-298 a file's folder and path (editorTabId), and BOARD_TAB for the chat's one Board tab. Its icon
//   and title come from its kind (components/chat/ChatSide.tsx).
// - The chat's cards (GA-298): the cards the chat is about (ChatThread.tasks, set by the Chat page) and the cards its
//   answers link (set by the conversation). The Board tab shows their project's board and marks them; an answer's files
//   are looked for in their project's folder first.
// - Tabs belong to the chat they were opened in, in the order they opened (a new one goes at the end). Another chat shows
//   its own; a chat's terminals keep running while another chat is shown.
// - Closing the shown tab shows the one to its right, else its left; closing the last hides the island, and the strip goes.
// - The strip: one icon per kind open in the chat, in the order Terminal, Editor, Board, Card, with the count. A click shows
//   that kind's last shown tab (showing the island), or hides the island when that kind is on show.
// - A terminal that leaves Hersir's list (closed anywhere, or its shell exited) leaves every chat's tabs.
// - HT-26: the Projects tab (kind projects, one per chat, PROJECTS_TAB) is always the first tab: every project, what runs
//   there and its active cards (components/chat/ChatProjects.tsx). A click on the status bar opens it, on a chip with that
//   project opened (openProjectsTab). It has no Alt key: Alt+1 to Alt+4 stay Terminal, Editor, Board and Card.
// - HT-48: a Coordinator's conversation (kind coordinator, by its project's key: openCoordinatorTab), "HT Coordinator":
//   its thread's messages and tool rows, a text box that writes to it directly, and Stop while it works
//   (components/chat/CoordinatorChat.tsx). It has no Alt key either.
import { useSyncExternalStore } from "react";
import { isMac } from "./keys";
import { nextAfterClose, terminalsNow, watchTerminals } from "./terminals";

// ---------- the kinds (pure parts) ----------

export type SideKind = "projects" | "terminal" | "editor" | "board" | "card" | "coordinator";
/** The strip's order (HT-26: Projects first; HT-48: a Coordinator's conversation last). */
export const SIDE_KINDS: readonly SideKind[] = ["projects", "terminal", "editor", "board", "card", "coordinator"];
/** Alt+1 to Alt+4's kinds, in order. */
export const KEY_KINDS: readonly SideKind[] = ["terminal", "editor", "board", "card"];
export const KIND_NAME: Record<SideKind, string> = { projects: "Projects", terminal: "Terminal", editor: "Editor", board: "Board", card: "Card",
  coordinator: "Coordinator" };

export type SideTab = { kind: SideKind; id: string };
/** A tab's key: its kind and its id ("terminal:7f3a…"). */
export const tabKey = (t: SideTab) => `${t.kind}:${t.id}`;
export const kindOf = (key: string): SideKind => key.slice(0, key.indexOf(":")) as SideKind;
export const idOf = (key: string): string => key.slice(key.indexOf(":") + 1);
/** A Card tab's id: the card's id, trimmed, in upper case (chips and ChatThread.tasks may differ in case). */
export const cardTabId = (identifier: string) => identifier.trim().toUpperCase();

/** One chat's side island: its tabs in the order they opened, the one shown, whether the island shows, and each kind's
 *  last shown tab (a click on the kind's icon shows it). */
export type ChatSide = {
  tabs: SideTab[];
  current: string | null;
  open: boolean;
  last: Partial<Record<SideKind, string>>;
};
export const NO_SIDE: ChatSide = { tabs: [], current: null, open: false, last: {} };

/** The kinds open in the chat, in the strip's order, with how many of each. */
export function kindsOpen(side: Pick<ChatSide, "tabs">): { kind: SideKind; count: number }[] {
  return SIDE_KINDS.map((kind) => ({ kind, count: side.tabs.filter((t) => t.kind === kind).length })).filter((k) => k.count > 0);
}
/** The kind on show (its icon selected), or null while the island is hidden. */
export const shownKind = (side: ChatSide): SideKind | null => (side.open && side.current ? kindOf(side.current) : null);
/** The kind's last shown tab, else its newest, else null. */
export function lastOfKind(side: ChatSide, kind: SideKind): string | null {
  const keys = side.tabs.filter((t) => t.kind === kind).map(tabKey);
  const last = side.last[kind];
  return last && keys.includes(last) ? last : keys[keys.length - 1] ?? null;
}

/** The tab shown, the island open, and the tab as its kind's last. */
export function withShown(side: ChatSide, key: string): ChatSide {
  if (!side.tabs.some((t) => tabKey(t) === key)) return side;
  return { ...side, current: key, open: true, last: { ...side.last, [kindOf(key)]: key } };
}
/** A tab opened: at the end (where it was, when it is open already), shown. The Projects tab goes first (HT-26). */
export function withTab(side: ChatSide, tab: SideTab): ChatSide {
  const key = tabKey(tab);
  const tabs = side.tabs.some((t) => tabKey(t) === key) ? side.tabs : tab.kind === "projects" ? [tab, ...side.tabs] : [...side.tabs, tab];
  return withShown({ ...side, tabs }, key);
}
/** Tabs closed: the shown one gives way to the one to its right, else its left; with none left the island hides. */
export function withoutTabs(side: ChatSide, gone: Set<string>): ChatSide {
  const was = side.tabs.map(tabKey);
  const tabs = side.tabs.filter((t) => !gone.has(tabKey(t)));
  if (tabs.length === side.tabs.length) return side;
  const now = tabs.map(tabKey);
  const current = side.current && now.includes(side.current) ? side.current
    : side.current ? nextAfterClose(was, side.current, now) : now[now.length - 1] ?? null;
  const last = Object.fromEntries(Object.entries(side.last).filter(([, k]) => !!k && now.includes(k)));
  if (current && side.open) last[kindOf(current)] = current;
  return { tabs, current, open: side.open && tabs.length > 0, last };
}
/** A click on the kind's icon (or its key): hides the island while that kind is on show, else shows its last tab. */
export function toggledKind(side: ChatSide, kind: SideKind): ChatSide {
  if (shownKind(side) === kind) return { ...side, open: false };
  const key = lastOfKind(side, kind);
  return key ? withShown(side, key) : side;
}

// ---------- the strip's words (design: The tool strip) ----------

/** The kind's key: Ctrl+` for Terminal (on all three systems, as today), Alt+2 to Alt+4 for the others (Option on macOS);
 *  none ("") for Projects. */
export const kindKey = (kind: SideKind, mac = isMac()) =>
  kind === "terminal" ? "Ctrl+`" : KEY_KINDS.includes(kind) ? `${mac ? "Option" : "Alt"}+${KEY_KINDS.indexOf(kind) + 1}` : "";
/** "Terminal, 2 open": the icon's label for screen readers, and its tooltip before the key. */
export const stripLabel = (kind: SideKind, count: number) => `${KIND_NAME[kind]}, ${count} open`;
/** "Terminal, 2 open (Ctrl+`)": the icon's title. */
export const stripTitle = (kind: SideKind, count: number, mac = isMac()) => {
  const key = kindKey(kind, mac);
  return key ? `${stripLabel(kind, count)} (${key})` : stripLabel(kind, count);
};
/** "Card · 3 open": the head of the icon's menu. */
export const stripMenuHead = (kind: SideKind, count: number) => `${KIND_NAME[kind]} · ${count} open`;

/** Close all on the Terminal icon while programs run (today's question, for one or more): "npm is still running in gizai 2.
 *  Close it and end npm?", "npm is still running in gizai 2, and sleep in gizai. Close all and end them?". */
export function closeAllQuestion(busy: { name: string; busy: string }[]): string {
  if (busy.length === 1) { const [s] = busy; return `${s!.busy} is still running in ${s!.name}. Close it and end ${s!.busy}?`; }
  const parts = busy.map((s) => `${s.busy} in ${s.name}`);
  parts[0] = `${busy[0]!.busy} is still running in ${busy[0]!.name}`;
  const list = parts.length === 2 ? `${parts[0]}, and ${parts[1]}` : `${parts.slice(0, -1).join(", ")}, and ${parts[parts.length - 1]}`;
  return `${list}. Close all and end them?`;
}

/** Alt+1 to Alt+4 (Option on macOS), read by where the key is (Digit1…), so the typed character doesn't matter: the kind
 *  whose icon it clicks. Alt+1 is Terminal's second key, after Ctrl+`. */
export function sideKindKey(e: { code: string; ctrlKey: boolean; shiftKey: boolean; altKey: boolean; metaKey: boolean }): SideKind | null {
  if (!e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return null;
  const m = /^Digit([1-4])$/.exec(e.code);
  return m ? KEY_KINDS[Number(m[1]) - 1] ?? null : null;
}

// ---------- every chat's side island, while Hersir runs ----------

/** The key while the page doesn't know its chat yet, and the one of Earlier chats (#/chats), which has tabs of its own. */
export const NO_CHAT = "none";
export const ARCHIVE = "archive";
export const chatSideKey = (id: string | undefined, archive: boolean) => id ?? (archive ? ARCHIVE : NO_CHAT);

const chats = new Map<string, ChatSide>();
let chat = NO_CHAT;
/** Counts up each time a tab is opened, picked or shown on the page: the tab shown then takes the focus. */
let focus = 0;
export type SideSnapshot = { chat: string; side: ChatSide; focus: number };
let snap: SideSnapshot = { chat, side: NO_SIDE, focus };
const subs = new Set<() => void>();

/** HT-48: opens the conversation of the Coordinator of the project with the key `key` beside the chat, or shows it. */
export function openCoordinatorTab(key: string) {
  const id = key.trim();
  if (id) openSideTab({ kind: "coordinator", id });
}
/** HT-31: the project a chat's Board tab was opened on from the Tasks page (null: all projects, the team's board), while
 *  that tab is open. Without one, the Board tab follows the chat's cards. */
const boardPins = new Map<string, string | null>();

const sideOf = (key: string) => chats.get(key) ?? NO_SIDE;
function setSide(key: string, next: ChatSide, focusIt = false) {
  if (next.tabs.length) chats.set(key, next);
  else chats.delete(key);
  if (!next.tabs.some((t) => t.kind === "board")) boardPins.delete(key);
  if (focusIt) focus += 1;
  publish();
}
function publish() {
  const side = sideOf(chat);
  if (snap.chat !== chat || snap.side !== side || snap.focus !== focus) snap = { chat, side, focus };
  subs.forEach((f) => f());
}

/** The list changed: a terminal that left it leaves every chat's tabs. */
function update() {
  const live = new Set(terminalsNow().map((s) => s.id));
  let changed = false;
  for (const [key, side] of chats) {
    const gone = new Set(side.tabs.filter((t) => t.kind === "terminal" && !live.has(t.id)).map(tabKey));
    if (!gone.size) continue;
    const next = withoutTabs(side, gone);
    if (next.tabs.length) chats.set(key, next);
    else chats.delete(key);
    changed = true;
  }
  if (changed) publish();
}
let watching = false;
function watch() {
  if (watching) return;
  watching = true;
  watchTerminals(update);
}

/** HT-28: Card tabs opened on the way to the chat you write in (a search hit chosen on another page), while the Chat page
 *  doesn't show it yet; null when nothing is on its way. */
let ahead: string[] | null = null;
/** HT-28: the page goes to the chat you write in: Card tabs opened until the Chat page shows a chat (not NO_CHAT, not
 *  ARCHIVE) open beside that one, not beside the chat shown last. */
export function toTheChatYouWriteIn() {
  ahead = ahead ?? [];
}

/** The chat the page shows (its id, NO_CHAT or ARCHIVE): the island and the strip are its. */
export function showChat(key: string) {
  if (ahead && key !== NO_CHAT && key !== ARCHIVE) {
    const ids = ahead;
    ahead = null;
    chat = key;
    if (ids.length) {
      watch();
      setSide(key, ids.reduce((side, id) => withTab(side, { kind: "card", id }), sideOf(key)), true);
      return;
    }
  }
  if (key === chat) return;
  chat = key;
  publish();
}
/** The chat on show now, for what opens a tab later (a terminal that starts): it goes to the chat it was asked in. */
export const chatNow = () => chat;
/** The chat's side island now, for code outside React. */
export const sideNow = (key = chat): ChatSide => sideOf(key);

/** Opens a tab in the chat (the one on show by default) and shows it, with the focus. */
export function openSideTab(tab: SideTab, key = chat) {
  watch();
  setSide(key, withTab(sideOf(key), tab), key === chat);
}
/** Opens tabs in the chat (those not open yet at the end, in their order) and shows the first, without the focus: what
 *  opens by itself as a chat opens (the cards a Chief-started chat is about, lib/chatCard.ts). */
export function openSideTabs(tabs: SideTab[], key = chat) {
  const [first] = tabs;
  if (!first) return;
  watch();
  const side = tabs.reduce(withTab, sideOf(key));
  setSide(key, withShown(side, tabKey(first)));
}
/** A Card tab (by the card's id, GA-259): opened at the end, or shown where it is, in the chat on show. A chip's click and
 *  a board's card open it so (GA-297). */
export function openCardTab(identifier: string) {
  const id = cardTabId(identifier);
  if (!id) return;
  // HT-28: on the way to the chat you write in, it opens there once the page shows it
  if (ahead) ahead = [...ahead.filter((x) => x !== id), id];
  else openSideTab({ kind: "card", id });
}
/** The Board tab's id: a chat has one, the board of the chat's project (else the team's), following its cards. */
export const BOARD_TAB = "board";
/** Opens the chat's Board tab, or shows it (Open board, Board in the menus, Alt+3 with none open). */
export const openBoardTab = () => openSideTab({ kind: "board", id: BOARD_TAB });
/** HT-31: a message sent from the Tasks page. The chat `key` opens its Board tab on the project you were on there (null:
 *  all projects), shown without the focus, so the chat's text box keeps it. The tab stays on that project until it closes. */
export function openBoardOn(key: string, projectId: string | null) {
  boardPins.set(key, projectId);
  openSideTabs([{ kind: "board", id: BOARD_TAB }], key);
}
/** The project the chat's Board tab was opened on (HT-31): its id, null for all projects, undefined when it follows the
 *  chat's cards. The chat on show by default. */
export const boardPinNow = (key = chat): string | null | undefined => boardPins.get(key);
const pinSnap = () => boardPinNow();
/** The Board tab's pin of the chat on show (boardPinNow). */
export function useBoardPin(): string | null | undefined {
  return useSyncExternalStore(subscribe, pinSnap, pinSnap);
}
/** HT-26: the Projects tab's id: a chat has one, always the first tab. */
export const PROJECTS_TAB = "projects";
/** HT-26: per chat, the project opened in its Projects tab (null: none). */
const projectsOpened = new Map<string, string | null>();
/** HT-26: opens the chat's Projects tab, or shows it, with the focus; with `projectId` (a click on its chip in the status bar)
 *  that project opened in it. */
export function openProjectsTab(projectId?: string | null, key = chat) {
  if (projectId !== undefined) projectsOpened.set(key, projectId);
  openSideTab({ kind: "projects", id: PROJECTS_TAB }, key);
}
/** The project opened in the Projects tab of the chat on show: its id, or null. */
export const projectOpenNow = (key = chat): string | null => projectsOpened.get(key) ?? null;
/** Opens a project in the chat's Projects tab, or closes it (null). */
export function openProjectIn(projectId: string | null, key = chat) {
  if ((projectsOpened.get(key) ?? null) === projectId) return;
  projectsOpened.set(key, projectId);
  publish();
}
const openedSnap = () => projectOpenNow();
/** The project opened in the Projects tab of the chat on show (null: none). */
export function useProjectOpened(): string | null {
  return useSyncExternalStore(subscribe, openedSnap, openedSnap);
}
/** An Editor tab's id: its folder (an EditorFolder id, a canonical path, which never holds //) and the file's path in it. */
export const editorTabId = (folder: string, path: string) => `${folder}//${path}`;
/** An Editor tab's folder and path, from its id. */
export function editorTabOf(id: string): { folder: string; path: string } {
  const at = id.indexOf("//");
  return at < 0 ? { folder: "", path: id } : { folder: id.slice(0, at), path: id.slice(at + 2) };
}
/** Whether any chat has the tab open (an Editor tab's file stays kept while one does). */
export const tabOpenAnywhere = (key: string) => [...chats.values()].some((s) => s.tabs.some((t) => tabKey(t) === key));

/** A tab picked (a click, ← and →, Ctrl+PgDn and Ctrl+PgUp): it shows, with the focus. */
export function showSideTab(key: string) {
  const side = sideOf(chat);
  if (side.tabs.some((t) => tabKey(t) === key)) setSide(chat, withShown(side, key), true);
}
/** Tabs leave the chat (closed, or moved to their own page). The caller ends what they hold (a terminal's shell). */
export function closeSideTabs(keys: string[], key = chat) {
  setSide(key, withoutTabs(sideOf(key), new Set(keys)));
}
/** Shows the island on the tab it had, with the focus; only while the chat has tabs. */
export function showSide() {
  const side = sideOf(chat);
  const newest = side.tabs[side.tabs.length - 1];
  const key = side.current ?? (newest ? tabKey(newest) : null);
  if (key) setSide(chat, withShown(side, key), true);
}
/** Hides the island (Hide, a click on the selected icon): terminals keep running, the strip stays. */
export function hideSide() {
  const side = sideOf(chat);
  if (side.open) setSide(chat, { ...side, open: false });
}
/** A click on the kind's icon in the strip, or its key: shows that kind's last tab, or hides the island while it is on show.
 *  Whether anything changed (a kind with nothing open does nothing). */
export function toggleSideKind(kind: SideKind): boolean {
  const side = sideOf(chat);
  const next = toggledKind(side, kind);
  if (next === side) return false;
  setSide(chat, next, next.open);
  return true;
}

const subscribe = (f: () => void) => {
  watch();
  subs.add(f);
  return () => { subs.delete(f); };
};
/** The chat on show, its side island and the focus count (the same snapshot on a server render, as tests do). */
export function useChatSide(): SideSnapshot {
  return useSyncExternalStore(subscribe, () => snap, () => snap);
}

// ---------- the chat's cards (GA-298) ----------

/** A chat's cards: those it is about (ChatThread.tasks) and those its answers link, each in upper case, in order. */
export type ChatCards = { about: string[]; named: string[] };
const NO_CARDS: ChatCards = { about: [], named: [] };
const cards = new Map<string, ChatCards>();
const cardSubs = new Set<() => void>();
/** The chat's cards of one part (about: the Chat page's, from ChatThread.tasks; named: the conversation's, from its answers). */
export function setChatCards(key: string, part: keyof ChatCards, ids: readonly string[]) {
  const was = cards.get(key) ?? NO_CARDS;
  const list = [...new Set(ids.map(cardTabId).filter(Boolean))];
  if (list.join(" ") === was[part].join(" ")) return;
  cards.set(key, { ...was, [part]: list });
  cardSubs.forEach((f) => f());
}
/** The chat's cards (the chat on show by default). */
export const chatCardsNow = (key = chat): ChatCards => cards.get(key) ?? NO_CARDS;
/** Every card of the chat once: those it is about first, then those its answers link. */
export const allChatCards = (c: ChatCards): string[] => [...new Set([...c.about, ...c.named])];
const subscribeCards = (f: () => void) => {
  cardSubs.add(f);
  subs.add(f);
  return () => { cardSubs.delete(f); subs.delete(f); };
};
const cardsSnap = () => chatCardsNow();
/** The cards of the chat on show. */
export function useChatCards(): ChatCards {
  return useSyncExternalStore(subscribeCards, cardsSnap, cardsSnap);
}

/** What the Chat page has right of the conversation: the island with the strip, the strip alone (the island hidden), or
 *  nothing. A string, so the page only draws again when it changes. */
const showing = (): "island" | "strip" | null => (!snap.side.tabs.length ? null : snap.side.open && snap.side.current ? "island" : "strip");
export function useSideShows(): "island" | "strip" | null {
  return useSyncExternalStore(subscribe, showing, showing);
}
