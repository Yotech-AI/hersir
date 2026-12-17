// Chat with the Chief (design system: ChatMessage, ToolCard, ChatSetup), in islands (GA-296, design/islands-chat). HT-9: #/chat
// is the one chat you write in (mainChat, HT-6). Every other chat is an earlier one: #/chat/<id> opens it to read, and Earlier
// chats (#/chats) lists them, reached from a link above the main chat's first message. On the right is what is open beside the
// chat: the side island while it shows and the tool strip on the window's right edge
// (components/chat/ChatSide.tsx). A card chip opens the card in a Card tab there (GA-297; Ctrl+click, Cmd+click on macOS, its
// page), and a chat the Chief started about cards opens them there the first time it opens.
// Without a Chief, a panel explains how to set one up.
// HT-25: the top bar carries the status bar (components/chat/StatusBar.tsx), one chip per project, also without a Chief.
// HT-28: the search icon before it opens the search (components/CommandPalette.tsx), as Ctrl+K (Cmd+K on macOS) does.
// HT-39 (Figma frame 01): the main chat's top bar holds only search, the status bar with the side-panel button at its end,
// "Chief paused" while it is, and the gear (Settings); the sidebar's menu button sits left of it while the sidebar is closed.
// HT-41: while the side panel shows, the gear is in its head and not here; while its Projects tab shows, the top bar has no
// status bar (the tab shows the same), and on its other tabs the status bar is compact.
// The Chat crumb, the Chief's chip, its settings and Open left it; an earlier chat and Earlier chats keep their crumbs.
import { useEffect } from "react";
import { Crown, MessagesSquare, Search, Settings } from "lucide-react";
import { openSearch } from "../lib/palette";
import { modKey } from "../lib/keys";
import { chatAgent, getChatThread, listChatThreads, mainChat } from "../api";
import { go, href } from "../router";
import { useData } from "../lib/useData";
import { useItemChat } from "../lib/waiting";
import { useDrawer } from "../lib/drawers";
import { useCurrentTeam } from "../lib/team";
import { chatSideKey, kindOf, openCardTab, openProjectsTab, setChatCards, useChatSide, useSideShows } from "../lib/chatSide";
import { openChatCardsOnce } from "../lib/chatCard";
import { BesideChat } from "../lib/besideChat";
import { ChatArchive } from "../components/chat/ChatArchive";
import { ChatSide, SidePanelButton, useChatSideLayout } from "../components/chat/ChatSide";
import { isWebApp } from "../lib/webApp";
import { ChatThread } from "../components/chat/ChatThread";
import { StatusBar } from "../components/chat/StatusBar";
import { useChatLive } from "../components/chat/useChat";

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
        <p className="muted">To start chatting, set up the Chief: an agent with Chat turned on. It runs Claude Code with Hersir's tools, so you can ask it to add clients, projects and tasks, set up agents, write docs and tell you what waits for you.</p>
        <button className="btn primary" onClick={() => { go({ page: "team" }); open({ kind: "agent", teamId, preset: { name: "Chief", role: "lead", chat: true } }); }}>
          <Crown className="icon" />Set up the Chief</button>
        <p className="faint small">In chat it works in a folder of its own and can read your linked repositories. It doesn't edit code or run commands: it hands that work to your agents as tasks.</p>
      </div>
    </div>
  );
}

/** In the web app a card opens its own address (GA-396), which shows Open this on a computer. */
const openCardPage = (identifier: string) => go({ page: "task", id: identifier });

/** `id`: the chat the address names; none, the one you write in. `archive`: Earlier chats (#/chats) instead of a conversation.
 *  `youId`: you, for the folder picker of New terminal and of Open in terminal under a message. `item`: what the Chief asked that the
 *  address names (#/chat?item=<id>, HT-7): the chat opens at it, and the next message answers it. `at`: a message the address
 *  names (#/chat?at=<id>, #/chat/<chat id>?at=<id>, HT-28): the chat opens at it, marked. */
export function ChatPage({ id: named, item, at, archive = false, youId = "" }: { id?: string; item?: string; at?: string; archive?: boolean; youId?: string }) {
  const asked = useItemChat(named, item);
  const agent = useData(() => chatAgent().then((a) => ({ a })));
  const live = useChatLive();
  const lead = agent.data?.a ?? null;
  // The chat you write in. Asked beside the Chief, so the page doesn't wait for one after the other, and again once there is a
  // Chief: without one there may be no such chat yet. `why`: it couldn't be had, also on a computer with an older Hersir.
  const main = useData(() => mainChat().then((chat) => ({ withLead: !!lead, chat, why: "" })).catch((e) => ({ withLead: !!lead, chat: null, why: String(e) })), [!!lead]);
  const mainThread = main.data?.chat ?? null;
  const mainKnown = !!mainThread || !!main.data?.withLead;
  const id = archive || asked.finding ? undefined : asked.id ?? mainThread?.id;
  const onMain = !!id && id === mainThread?.id;
  const readOnly = !!id && !!mainThread && !onMain;
  const earlier = useData(() => (readOnly ? getChatThread(id!) : Promise.resolve(null)), [readOnly ? id : null]);
  const thread = onMain ? mainThread : earlier.data && earlier.data.id === id ? earlier.data : undefined;
  // whether there are earlier chats, for the link above the main chat's first message: any besides it
  const newest = useData(() => (onMain ? listChatThreads(2) : Promise.resolve(null)), [onMain]);
  const hasEarlier = onMain && !!newest.data?.some((t) => t.id !== id);
  const layout = useChatSideLayout(!!lead, chatSideKey(id, archive));
  // HT-25: with the side panel open the status bar's chips show name and count only
  const sideOpen = useSideShows() === "island";
  // HT-41: the Projects tab shows what the status bar does
  const { side } = useChatSide();
  const projectsShown = sideOpen && !!side.current && kindOf(side.current) === "projects";
  // A chat the Chief started about cards: the first time it opens, its cards open beside it, the first one shown (once per
  // chat, also after a restart: lib/chatCard.ts).
  const cards = thread ? thread.tasks?.join(" ") ?? "" : "";
  // the web app (GA-396) has no side island: a card opens its address there, which says to open it on a computer
  const web = isWebApp();
  useEffect(() => {
    if (lead && id && cards && !web) openChatCardsOnce(id, cards.split(" "));
  }, [!!lead, id, cards]); // eslint-disable-line react-hooks/exhaustive-deps
  // they are the chat's cards (GA-298): the Board tab shows their project's board and marks them
  useEffect(() => { if (id && thread?.id === id) setChatCards(id, "about", cards ? cards.split(" ") : []); }, [id, cards, thread?.id]);
  return (
    <>
      <div className="topbar chat-topbar">
        {(archive || readOnly) && (
          <div className="crumbs"><a href={href({ page: "chat" })}>Chat</a>
            {archive && <><span className="sep">/</span><span>Earlier chats</span></>}
            {readOnly && <><span className="sep">/</span><a href={href({ page: "chats" })}>Earlier chats</a></>}</div>
        )}
        <div className="actions chat-actions">
          <button type="button" className="btn ghost sm icon-only chat-search" aria-label="Search" title={`Search (${modKey()}+K)`}
            onClick={openSearch}><Search className="icon" /></button>
          {!projectsShown && <StatusBar compact={sideOpen} onOpen={lead && !web ? openProjectsTab : undefined} end={lead && !web ? <SidePanelButton youId={youId} /> : undefined} />}
          {lead && lead.status !== "active" && <span className="chat-paused">Chief paused</span>}
          {!sideOpen && (
            <button type="button" className="btn ghost sm icon-only chat-gear" aria-label="Settings" title="Settings" onClick={() => go({ page: "settings" })}>
              <Settings className="icon" /></button>
          )}
        </div>
      </div>
      {agent.error && <div className="error-banner">{agent.error}</div>}
      {lead && mainKnown && main.data?.why && <div className="error-banner" role="alert">{main.data.why}</div>}
      {agent.data && !lead && <ChatSetup />}
      {lead && (
        <BesideChat.Provider value={web ? openCardPage : openCardTab}>
          <div className={layout}>
            {mainKnown && (archive ? <ChatArchive live={live} main={mainThread?.id} />
              : id && <ChatThread threadId={id} thread={thread} agent={lead} youId={youId} item={item} at={at} readOnly={readOnly} earlier={hasEarlier} />)}
            {!web && <ChatSide youId={youId} />}
          </div>
        </BesideChat.Provider>
      )}
    </>
  );
}
