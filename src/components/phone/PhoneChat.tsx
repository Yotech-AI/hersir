// The Chief's chat on a phone (GA-398; design/hersir-phone.md P10, GA-321): the web app under 600px. HT-10: as on the Chat
// page (HT-9), #/chat is the one chat you write in, full screen. Every other chat is an earlier one: #/chat/<id> opens it to
// read, with Back and its title, and Earlier chats (#/chats) lists them with a search field over them. A push about an item
// (#/chat?item=<id>, HT-7) opens the chat it was asked in at that item. The conversation and its message box are the Chat
// page's own (ChatThread), with the phone's message box, and the Chief's waiting calls with Approve and Discard full width
// (app.css). The desktop's side island isn't drawn: a card's link opens its address, which says to open it on a computer
// (PhoneOnComputer).
//
// HT-146 (design/pwa-2/README.md, C8 to C10): the chat you write in has ☰ at its top bar's left and the computer's name
// with ⌄ in the middle, and the Places bar under its text box; an earlier chat and Earlier chats are one level down, with
// Back and no Places bar. Earlier chats are in the side menu, so the link above the chat's first message is gone.
import { useEffect, type ReactNode } from "react";
import { ChevronLeft } from "lucide-react";
import { Icon } from "../../web/Icon";
import { chatAgent, getChatThread, mainChat } from "../../api";
import { useData } from "../../lib/useData";
import { useItemChat } from "../../lib/waiting";
import { ChatSetup } from "../../pages/ChatPage";
import { ChatArchive } from "../chat/ChatArchive";
import { ChatThread } from "../chat/ChatThread";
import { useChatLive } from "../chat/useChat";
import { goBack, watchSteps } from "./back";

/** The phone's top bar, 48 high on page (HT-146): ☰ or Back on the left, the place's title in the middle, and its actions
 *  on the right. */
export function PhoneTopBar({ left, title, children }: { left?: ReactNode; title: ReactNode; children?: ReactNode }) {
  return (
    <header className="phone-top">
      <span className="phone-top-start">{left}</span>
      <h1 className="phone-title">{title}</h1>
      <span className="phone-top-end">{children}</span>
    </header>
  );
}

/** Back, to the step before when it is the web app's, else to the chat. */
export function BackButton() {
  return (
    <button type="button" className="btn ghost icon-only" aria-label="Back" title="Back" onClick={() => goBack({ page: "chat" })}>
      <Icon icon={ChevronLeft} size={22} /></button>
  );
}

/** `id`: an earlier chat, to read; none: the one you write in. `item`: what the Chief asked that the address names
 *  (#/chat?item=<id>, where a push goes, HT-7): the chat it asked in opens at it, and the next message answers it. `archive`:
 *  Earlier chats (#/chats). `at`: a message the chat opens at, marked (HT-28: a search hit, from the side menu's Search chats
 *  and cards). For the chat you write in (HT-146): `menu`, ☰ at its top bar's left; `computer`, its title, the
 *  computer's name with ⌄; `places`, the Places bar under its text box. An earlier chat and Earlier chats have Back there,
 *  their title and no Places bar. `band`: the computer went offline while this was open (P13): the band at the island's
 *  top, the page under it at 50 % and every write disabled. */
export function PhoneChat({ id: named, item, at, archive = false, menu, computer, places, band }: {
  id?: string; item?: string; at?: string; archive?: boolean; menu?: ReactNode; computer?: ReactNode; places?: ReactNode; band?: ReactNode;
}) {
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
  // an earlier chat (also one a push names): Back and its title; the main chat, and while it is found: ☰, the computer and
  // the Places bar
  const back = readOnly || (!!named && !onMain);
  return (
    <>
      {back ? <PhoneTopBar left={<BackButton />} title={thread?.title ?? ""} /> : <PhoneTopBar left={menu} title={computer ?? "Chat"} />}
      {body(lead && id && (
        <ChatThread threadId={id} thread={thread} agent={lead} item={item} at={at} readOnly={readOnly} />
      ))}
      {!back && places}
    </>
  );
}
