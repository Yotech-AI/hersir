// The Chief's chat on a phone (GA-398; design/hersir-phone.md P9 and P10, GA-321): the web app under 600px. The chats'
// list (#/chat): Pinned and Recent, each row the chat's title, when, Waiting for your OK while the Chief's calls wait
// in it, and the last of your messages and the Chief's (The Chief: … or You: …, which PC sends); New chat in the top bar (#/chat/new) and the Archive at the list's foot (#/chats). A chat is full screen
// (#/chat/<id>): Back to the list, its title, and More (Pin to the top or Unpin, New chat); the conversation and its
// message box are the Chat page's own (ChatThread), with the phone's message box, and the Chief's waiting calls with
// Approve and Discard full width (app.css). The desktop's chat list and side island aren't drawn: a card's link opens its
// address, which says to open it on a computer (PhoneOnComputer).
import { useEffect, type ReactNode } from "react";
import { ArrowLeft, EllipsisVertical, History, Pin, PinOff, SquarePen } from "lucide-react";
import { chatAgent, getChatThread, listChatThreads } from "../../api";
import { href } from "../../router";
import { useData } from "../../lib/useData";
import { useItemChat } from "../../lib/waiting";
import { relTime } from "../../lib/format";
import { chatLabel, chatLabelTitle, chatWaits } from "../../lib/inbox";
import { RECENT_MAX } from "../../lib/chat";
import { ChatSetup } from "../../pages/ChatPage";
import { ChatArchive } from "../chat/ChatArchive";
import { ChatThread } from "../chat/ChatThread";
import { useChatLive } from "../chat/useChat";
import { usePins, type Pins } from "../chat/usePins";
import { useRenames, type Renames } from "../chat/useRenames";
import { Popover } from "../Popover";
import { goBack, replaceRoute, watchSteps } from "./back";
import type { ChatStatus, ChatThread as Thread } from "../../types";

/** A new chat's address on the phone, #/chat/new: #/chat is the list there. A chat's id is never "new". */
export const NEW_CHAT = "new";

/** The phone's top bar, on the background (P9, P10): a 44px button on the left, the place's name, and its actions. */
export function PhoneTopBar({ left, title, children }: { left?: ReactNode; title: ReactNode; children?: ReactNode }) {
  return (
    <header className="phone-top">
      {left}
      <h1 className="phone-title">{title}</h1>
      {children}
    </header>
  );
}

/** Back, to the step before when it is the web app's, else to the chats' list. */
export function BackButton() {
  return (
    <button type="button" className="btn ghost icon-only" aria-label="Back" title="Back" onClick={() => goBack({ page: "chat" })}>
      <ArrowLeft className="icon" /></button>
  );
}

/** A message's text on one line, for the chats list: links as their text, Markdown's marks and line breaks left out. */
export function oneLine(text: string): string {
  return text
    .replace(/```[^\n]*\n?/g, " ")
    .replace(/!\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/\[((?:\\.|[^\\\]\n])+)\]\([^)\s]+\)/g, "$1")
    .replace(/^\s{0,3}(?:#{1,6}\s+|>\s?|[-*+]\s+(?:\[[ xX]\]\s+)?|\d+[.)]\s+)/gm, "")
    .replace(/(\*\*|__|~~|`)/g, "")
    // italics with one star or underscore (*KADE-101*, _done_), not an escaped one, a star between spaces or snake_case
    .replace(/(^|[^\\*\w])\*(?=[^\s*])([^*\n]*?[^\s*\\])\*(?![*\w])/gm, "$1$2")
    .replace(/(^|[^\\_\w])_(?=[^\s_])([^_\n]*?[^\s_\\])_(?![_\w])/gm, "$1$2")
    .replace(/\\([\\`*_{}[\]()#+\-.!|>~])/g, "$1")
    .replace(/\s+/g, " ")
    .trim();
}

/** P9's last line: whose message it is and its text. */
function lastLine(t: Thread): string | null {
  const text = t.lastText ? oneLine(t.lastText) : "";
  if (!text) return null;
  return `${t.lastRole === "user" ? "You" : "The Chief"}: ${text}`;
}

/** A chat in the list: its title and when, Waiting for your OK while calls wait in it (the desktop's label otherwise), and
 *  the last of your messages and the Chief's (P9). */
function Row({ t, live, renames }: { t: Thread; live: boolean; renames: Renames }) {
  const calls = (t.pendingActions ?? 0) > 0;
  const label = calls ? "Waiting for your OK" : chatLabel(t);
  const last = lastLine(t);
  return (
    <a className="phone-th" href={href({ page: "chat", id: t.id })}>
      <span className="phone-th-top">
        {live && <span className="pulse" />}
        <span className="phone-th-title">{renames.title(t)}</span>
        <span className="phone-th-when">{relTime(t.updatedAt)}</span>
      </span>
      {label && <span className="phone-th-badge"><span className={`badge ${calls || chatWaits(t) ? "needs" : "outline"}`} title={chatLabelTitle(t)}>{label}</span></span>}
      {last && <span className="phone-th-last">{last}</span>}
    </a>
  );
}

/** P9: Pinned and Recent, then the Archive. */
function ChatList({ threads, pins, renames, live }: { threads: Thread[] | null; pins: Pins; renames: Renames; live: ChatStatus[] }) {
  const recent = (threads ?? []).filter((t) => !pins.has(t.id));
  const on = (t: Thread) => live.some((l) => l.threadId === t.id);
  const none = threads !== null && threads.length === 0 && pins.list.length === 0;
  return (
    <nav className="phone-threads" aria-label="Chats">
      {none && <div className="empty"><b>No chats yet.</b><span>Start one with New chat.</span></div>}
      {pins.list.length > 0 && <div className="nav-label">Pinned</div>}
      {pins.list.map((t) => <Row key={t.id} t={t} live={on(t)} renames={renames} />)}
      {recent.length > 0 && <div className="nav-label">Recent</div>}
      {recent.map((t) => <Row key={t.id} t={t} live={on(t)} renames={renames} />)}
      {!none && threads !== null && (
        <a className="phone-th phone-th-archive" href={href({ page: "chats" })} title="Every chat, with a search through their titles and messages">
          <span className="phone-th-top"><History className="icon" /><span className="phone-th-title">Archive</span></span></a>
      )}
    </nav>
  );
}

/** The thread's More: Pin to the top or Unpin, and New chat. */
function More({ thread, pins }: { thread?: Thread; pins: Pins }) {
  return (
    <Popover align="right" label="More" button={(open) => (
      <button type="button" className={`btn ghost icon-only${open ? " on" : ""}`} aria-label="More" title="More"><EllipsisVertical className="icon" /></button>
    )}>
      {(close) => (
        <>
          {thread && (
            <button type="button" role="menuitem" className="opt" onClick={() => { close(); pins.toggle(thread); }}>
              {pins.has(thread.id) ? <><PinOff className="icon sm" />Unpin</> : <><Pin className="icon sm" />Pin to the top</>}</button>
          )}
          <a role="menuitem" className="opt" href={href({ page: "chat", id: NEW_CHAT })} onClick={close}><SquarePen className="icon sm" />New chat</a>
        </>
      )}
    </Popover>
  );
}

/** `id`: a chat, or NEW_CHAT; none: the list. `item`: what the Chief asked that the address names (#/chat?item=<id>, where a
 *  push goes, HT-7): the chat it asked in, and the next message answers it. `archive`: Chat → Archive (#/chats). `chip`: the computer chip (GA-397, P3),
 *  at the left of the list's top bar, where a chat and the Archive have Back. `band`: the computer went offline while this
 *  was open (P13): the band at the island's top, the page under it at 50 % and every write (More's Pin) disabled. */
export function PhoneChat({ id: named, item, archive = false, chip, band }: { id?: string; item?: string; archive?: boolean; chip?: ReactNode; band?: ReactNode }) {
  useEffect(() => { watchSteps(); }, []);
  const { id, finding } = useItemChat(named, item);
  const agent = useData(() => chatAgent().then((a) => ({ a })));
  const threads = useData(() => listChatThreads(RECENT_MAX));
  const pins = usePins();
  const renames = useRenames();
  const live = useChatLive();
  const lead = agent.data?.a ?? null;
  const fresh = id === NEW_CHAT;
  const threadId = fresh ? undefined : id;
  const newest = threads.data ?? [];
  const listed = threadId ? newest.find((t) => t.id === threadId) : undefined;
  // a chat older than the 30 newest (from the Archive or Pinned) is asked for on its own, as on the Chat page
  const older = useData(() => (threadId && !listed ? getChatThread(threadId) : Promise.resolve(null)), [threadId, !listed]);
  const thread = listed ?? (older.data && older.data.id === threadId ? older.data : undefined)
    ?? (threadId ? pins.list.find((t) => t.id === threadId) : undefined);
  const errors = (
    <>
      {agent.error && <div className="error-banner">{agent.error}</div>}
      {(renames.error || pins.error) && <div className="toast" role="status">{renames.error || pins.error}</div>}
    </>
  );
  // the page stays the same element with the band or without, so a chat keeps its place and its draft under it
  const body = (inside: ReactNode) => (
    <div className="phone-island">
      {band}
      <div className={`phone-page${band ? " host-gone" : ""}`} inert={band ? true : undefined}>
        {errors}
        {agent.data && !lead ? <ChatSetup /> : inside}
      </div>
    </div>
  );
  const writes = (node: ReactNode) => (band ? <span className="phone-top-off" inert>{node}</span> : node);

  if (archive) {
    return (
      <>
        <PhoneTopBar left={<BackButton />} title="Archive" />
        {body(lead && <ChatArchive live={live} pins={pins} />)}
      </>
    );
  }
  if (id || finding) {
    return (
      <>
        <PhoneTopBar left={<BackButton />} title={fresh ? "New chat" : thread ? renames.title(thread) : ""}>
          {lead && writes(<More thread={thread} pins={pins} />)}
        </PhoneTopBar>
        {body(lead && !finding && (
          // the first message makes the chat: its address takes this step's place, so Back goes to the list
          <ChatThread threadId={threadId ?? null} thread={thread} agent={lead} item={item}
            onCreated={(made) => replaceRoute({ page: "chat", id: made })} />
        ))}
      </>
    );
  }
  return (
    <>
      <PhoneTopBar left={chip} title="Chat">
        {lead && <a className="btn ghost icon-only" href={href({ page: "chat", id: NEW_CHAT })} aria-label="New chat" title="New chat"><SquarePen className="icon" /></a>}
      </PhoneTopBar>
      {body(lead && <ChatList threads={threads.data} pins={pins} renames={renames} live={live} />)}
    </>
  );
}
