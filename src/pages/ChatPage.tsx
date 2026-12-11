// Chat with the Team Lead (design system: ChatMessage, ToolCard, ChatSetup), in islands (GA-296, design/islands-chat): on the
// left the pinned chats (Pinned, GA-257) and the 30 newest chats (Recent), each with Pin and Rename (GA-309), with Archive
// under them, the conversation or the Archive (#/chats) in the middle, and on the right what is open beside the chat: the
// side island while it shows and the tool strip on the window's right edge (Open in the top bar,
// components/chat/ChatSide.tsx). A card chip opens the card in
// a Card tab there (GA-297; Ctrl+click, Cmd+click on macOS, its page), and a chat the Chief started about cards opens them
// there the first time it opens.
// Without a Team Lead, a panel explains how to set one up.
import { useEffect, useRef, useState } from "react";
import { Crown, History, MessagesSquare, Plus, Settings } from "lucide-react";
import { chatAgent, getChatThread, listChatThreads } from "../api";
import { go, href } from "../router";
import { useData } from "../lib/useData";
import { useItemChat } from "../lib/waiting";
import { useDrawer } from "../lib/drawers";
import { useCurrentTeam } from "../lib/team";
import { relTime } from "../lib/format";
import { chatLabel, chatLabelTitle, chatWaits } from "../lib/inbox";
import { RECENT_MAX } from "../lib/chat";
import { chatSideKey, openCardTab, setChatCards } from "../lib/chatSide";
import { openChatCardsOnce } from "../lib/chatCard";
import { BesideChat } from "../lib/besideChat";
import { Avatar } from "../components/Avatar";
import { ChatArchive } from "../components/chat/ChatArchive";
import { useWorkspace } from "../lib/hosts";
import { ChatSide, OpenButton, useChatSideLayout } from "../components/chat/ChatSide";
import { isWebApp } from "../lib/webApp";
import { ChatThread } from "../components/chat/ChatThread";
import { PinButton } from "../components/chat/PinButton";
import { ChatNameInput, RenameButton } from "../components/chat/RenameChat";
import { useChatLive } from "../components/chat/useChat";
import { usePins, type Pins } from "../components/chat/usePins";
import { useRenames, type Renames } from "../components/chat/useRenames";
import type { ChatStatus, ChatThread as Thread } from "../types";

export function ChatSetup() {
  const open = useDrawer();
  const [teamId] = useCurrentTeam();
  // the web app (GA-396) shows only the chat: the Chief is set up on the computer
  if (isWebApp()) {
    return (
      <div className="chat-setup">
        <div className="panel setup-card">
          <span className="setup-icon"><MessagesSquare className="icon lg" /></span>
          <h2>Chat with your Chief</h2>
          <p className="muted">Set up the Chief on your computer first: Team, then an agent with Chat turned on.</p>
        </div>
      </div>
    );
  }
  return (
    <div className="chat-setup">
      <div className="panel setup-card">
        <span className="setup-icon"><MessagesSquare className="icon lg" /></span>
        <h2>Chat with your Chief</h2>
        <p className="muted">To start chatting, set up the Chief: an agent with Chat turned on. It runs Claude Code with Hersir's tools, so you can ask it to add clients, projects and tasks, set up agents, write docs and read your inbox.</p>
        <button className="btn primary" onClick={() => { go({ page: "team" }); open({ kind: "agent", teamId, preset: { name: "Chief", role: "lead", chat: true } }); }}>
          <Crown className="icon" />Set up the Chief</button>
        <p className="faint small">In chat it works in a folder of its own and can read your linked repositories. It doesn't edit code or run commands: it hands that work to your agents as tasks.</p>
      </div>
    </div>
  );
}

/** A chat on the left, under Pinned or Recent: its link, and beside it its pin button (on hover and focus, always once
 *  pinned) and its Rename button (on hover and focus, GA-309). Rename, a double-click on the link or F2 on it makes the
 *  title an input; meanwhile the link is a plain row, so a click in the input doesn't open the chat. */
function ThreadRow({ t, on, live, pins, renames }: { t: Thread; on: boolean; live: ChatStatus[]; pins: Pins; renames: Renames }) {
  const pinned = pins.has(t.id);
  const title = renames.title(t);
  const [renaming, setRenaming] = useState(false);
  const link = useRef<HTMLAnchorElement>(null);
  // After Enter or Escape in the input the focus goes back to the chat's link; after a click elsewhere it stays there.
  const back = useRef(false);
  useEffect(() => { if (!renaming && back.current) { back.current = false; link.current?.focus(); } }, [renaming]);
  const end = (name: string | null, byKey: boolean) => {
    back.current = byKey;
    setRenaming(false);
    if (name !== null) renames.rename(t, name);
  };
  const head = (
    <span className="t">{live.some((l) => l.threadId === t.id) && <span className="pulse" />}
      {chatLabel(t) && <span className={`badge ${chatWaits(t) ? "needs" : "outline"}`} title={chatLabelTitle(t)}>{chatLabel(t)}</span>}
      {renaming ? <ChatNameInput name={title} onEnd={end} /> : <span className="ellipsis">{title}</span>}</span>
  );
  return (
    <div className={`th-row${pinned ? " pinned" : ""}${renaming ? " renaming" : ""}`}>
      {renaming ? <div className={`th${on ? " on" : ""}`}>{head}<span className="when">{relTime(t.updatedAt)}</span></div> : (
        <a ref={link} className={`th${on ? " on" : ""}`} href={href({ page: "chat", id: t.id })} aria-current={on ? "page" : undefined}
          onMouseDown={(e) => { if (e.detail > 1) e.preventDefault(); }} // a double-click selects no word in the title
          onDoubleClick={(e) => { e.preventDefault(); setRenaming(true); }}
          onKeyDown={(e) => { if (e.key === "F2") { e.preventDefault(); setRenaming(true); } }}>
          {head}
          <span className="when">{relTime(t.updatedAt)}</span>
        </a>
      )}
      <PinButton id={t.id} pinned={pinned} onToggle={() => pins.toggle(t)} />
      {!renaming && <RenameButton onRename={() => setRenaming(true)} />}
    </div>
  );
}

/** In the web app a card opens its own address (GA-396), which shows Open this on a computer. */
const openCardPage = (identifier: string) => go({ page: "task", id: identifier });

/** `archive`: Chat → Archive (#/chats) instead of a conversation. `youId`: you, for the folder picker of Open and of Open
 *  in terminal under a message. `item`: what the Chief asked that the address names (#/chat?item=<id>, HT-7): the chat it asked
 *  in opens, and the next message answers it. */
export function ChatPage({ id: named, item, archive = false, youId = "" }: { id?: string; item?: string; archive?: boolean; youId?: string }) {
  const { id, finding } = useItemChat(named, item);
  const agent = useData(() => chatAgent().then((a) => ({ a })));
  const threads = useData(() => listChatThreads(RECENT_MAX));
  const pins = usePins();
  const renames = useRenames();
  const live = useChatLive();
  const open = useDrawer();
  const lead = agent.data?.a ?? null;
  const newest = threads.data ?? [];
  // A pinned chat is under Pinned only, also when it is one of the 30 newest.
  const recent = newest.filter((t) => !pins.has(t.id));
  const listed = id ? newest.find((t) => t.id === id) : undefined;
  // A chat older than the 30 newest (opened from the Archive or Pinned) is asked for on its own: its title, its Runs on.
  // Pinned has it meanwhile, and the answer stays when it is unpinned.
  const older = useData(() => (id && !listed ? getChatThread(id) : Promise.resolve(null)), [id, !listed]);
  const thread = listed ?? (older.data && older.data.id === id ? older.data : undefined)
    ?? (id ? pins.list.find((t) => t.id === id) : undefined);
  const working = live.length > 0;
  // GA-328: on another computer's workspace the chat is that computer's Chief: "Chief on PC"
  const ws = useWorkspace();
  const chiefOn = (name: string) => (ws.remote && ws.shown ? `${name} on ${ws.shown.name}` : name);
  const side = useChatSideLayout(!!lead, chatSideKey(id, archive));
  // A chat the Chief started about cards: the first time it opens, its cards open beside it, the first one shown (once per
  // chat, also after a restart: lib/chatCard.ts).
  const cards = thread && thread.id === id ? thread.tasks?.join(" ") ?? "" : "";
  // the web app (GA-396) has no side island: a card opens its address there, which says to open it on a computer
  const web = isWebApp();
  useEffect(() => {
    if (lead && id && cards && !web) openChatCardsOnce(id, cards.split(" "));
  }, [!!lead, id, cards]); // eslint-disable-line react-hooks/exhaustive-deps
  // they are the chat's cards (GA-298): the Board tab shows their project's board and marks them
  useEffect(() => { if (id && thread?.id === id) setChatCards(id, "about", cards ? cards.split(" ") : []); }, [id, cards, thread?.id]);
  return (
    <>
      <div className="topbar">
        <div className="crumbs"><a href={href({ page: "chat" })}>Chat</a>
          {archive ? <><span className="sep">/</span><span>Archive</span></>
            : thread && <><span className="sep">/</span><span className="ellipsis">{renames.title(thread)}</span>
              <PinButton id={thread.id} pinned={pins.has(thread.id)} onToggle={() => pins.toggle(thread)} /></>}</div>
        {lead && (
          <div className="actions">
            <a className="lead-chip" href={href({ page: "agent", id: lead.actorId })} title={`${lead.name}: open its page`}>
              <Avatar name={lead.name} kind="agent" size="sm" role={lead.roleKey} /><span>{chiefOn(lead.name)}</span>
              {working ? <span className="live-tag"><span className="pulse" />working</span> : lead.status !== "active" ? <span className="faint">paused</span> : null}
            </a>
            {!web && <button className="btn ghost sm icon-only" title={`${lead.name} settings`} aria-label={`${lead.name} settings`} onClick={() => open({ kind: "agent", id: lead.actorId })}><Settings className="icon" /></button>}
            {!web && <OpenButton youId={youId} />}
            <button className="btn sm" onClick={() => go({ page: "chat" })}><Plus className="icon" />New chat</button>
          </div>
        )}
      </div>
      {agent.error && <div className="error-banner">{agent.error}</div>}
      {agent.data && !lead && <ChatSetup />}
      {lead && (
        <BesideChat.Provider value={web ? openCardPage : openCardTab}>
          <div ref={side.chatRef} className={side.className}>
            <aside className="chat-threads" aria-label="Chats">
              <div className="chat-threads-list" data-pins="">
                <a className={`th${!id && !archive && !finding ? " on" : ""}`} href={href({ page: "chat" })}><span className="t"><Plus className="icon sm" />New chat</span></a>
                {pins.list.length > 0 && <div className="nav-label">Pinned</div>}
                {pins.list.map((t) => <ThreadRow key={t.id} t={t} on={t.id === id} live={live} pins={pins} renames={renames} />)}
                {recent.length > 0 && <div className="nav-label">Recent</div>}
                {recent.map((t) => <ThreadRow key={t.id} t={t} on={t.id === id} live={live} pins={pins} renames={renames} />)}
              </div>
              {(newest.length > 0 || pins.list.length > 0) && (
                <div className="chat-threads-foot">
                  <a className={`th${archive ? " on" : ""}`} href={href({ page: "chats" })} aria-current={archive ? "page" : undefined}
                    title="Every chat, with a search through their titles and messages"><span className="t"><History className="icon sm" />Archive</span></a>
                </div>
              )}
            </aside>
            {archive ? <ChatArchive live={live} pins={pins} /> : !finding && <ChatThread threadId={id ?? null} thread={thread} agent={lead} youId={youId} item={item} />}
            {!web && <ChatSide youId={youId} />}
          </div>
        </BesideChat.Provider>
      )}
      {(renames.error || pins.error) && <div className="toast" role="status">{renames.error || pins.error}</div>}
    </>
  );
}
