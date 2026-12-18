// The Chief's chat on a phone (GA-398; design/hersir-phone.md P10, GA-321): the web app under 600px. HT-10: as on the Chat
// page (HT-9), #/chat is the one chat you write in, full screen, with the computer chip at the left of its top bar. Every
// other chat is an earlier one: #/chat/<id> opens it to read, with Back and its title, and Earlier chats (#/chats) lists them,
// reached from a link above the main chat's first message. A push about an item (#/chat?item=<id>, HT-7) opens the chat it was
// asked in at that item. The conversation and its message box are the Chat page's own (ChatThread), with the phone's message
// box, and the Chief's waiting calls with Approve and Discard full width (app.css). The desktop's side island isn't drawn: a
// card's link opens its address, which says to open it on a computer (PhoneOnComputer).
import { useEffect, type ReactNode } from "react";
import { ArrowLeft } from "lucide-react";
import { Icon } from "../../web/Icon";
import { chatAgent, getChatThread, listChatThreads, mainChat } from "../../api";
import { useData } from "../../lib/useData";
import { useItemChat } from "../../lib/waiting";
import { ChatSetup } from "../../pages/ChatPage";
import { ChatArchive } from "../chat/ChatArchive";
import { ChatThread } from "../chat/ChatThread";
import { useChatLive } from "../chat/useChat";
import { goBack, watchSteps } from "./back";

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

/** Back, to the step before when it is the web app's, else to the chat. */
export function BackButton() {
  return (
    <button type="button" className="btn ghost icon-only" aria-label="Back" title="Back" onClick={() => goBack({ page: "chat" })}>
      <Icon icon={ArrowLeft} size={22} /></button>
  );
}

/** `id`: an earlier chat, to read; none: the one you write in. `item`: what the Chief asked that the address names
 *  (#/chat?item=<id>, where a push goes, HT-7): the chat it asked in opens at it, and the next message answers it. `archive`:
 *  Earlier chats (#/chats). `chip`: the computer chip (GA-397, P3), at the left of the main chat's top bar, where an earlier
 *  chat and Earlier chats have Back. `band`: the computer went offline while this was open (P13): the band at the island's
 *  top, the page under it at 50 % and every write disabled. */
export function PhoneChat({ id: named, item, archive = false, chip, band }: { id?: string; item?: string; archive?: boolean; chip?: ReactNode; band?: ReactNode }) {
  useEffect(() => { watchSteps(); }, []);
  const asked = useItemChat(named, item);
  const agent = useData(() => chatAgent().then((a) => ({ a })));
  const live = useChatLive();
  const lead = agent.data?.a ?? null;
  // The chat you write in, as on the Chat page: asked again once there is a Chief, and `why` it couldn't be had.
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
  // the page stays the same element with the band or without, so the chat keeps its place and its draft under it
  const body = (inside: ReactNode) => (
    <div className="phone-island">
      {band}
      <div className={`phone-page${band ? " host-gone" : ""}`} inert={band ? true : undefined}>
        {agent.error && <div className="error-banner">{agent.error}</div>}
        {lead && mainKnown && main.data?.why && <div className="error-banner" role="alert">{main.data.why}</div>}
        {agent.data && !lead ? <ChatSetup /> : lead && mainKnown && inside}
      </div>
    </div>
  );

  if (archive) {
    return (
      <>
        <PhoneTopBar left={<BackButton />} title="Earlier chats" />
        {body(<ChatArchive live={live} main={mainThread?.id} />)}
      </>
    );
  }
  // an earlier chat (also one a push names): Back and its title; the main chat, and while it is found: the chip and Chat
  const back = readOnly || (!!named && !onMain);
  return (
    <>
      {back ? <PhoneTopBar left={<BackButton />} title={thread?.title ?? ""} /> : <PhoneTopBar left={chip} title="Chat" />}
      {body(lead && id && (
        <ChatThread threadId={id} thread={thread} agent={lead} item={item} readOnly={readOnly} earlier={hasEarlier} />
      ))}
    </>
  );
}
