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
//
// HT-150 (design/pwa-2/README.md, C6 and C7): with the phone offline or the computer asleep the chat stays, with the band
// above it (`notice`), and stays writable: a message written then waits on the phone (ChatThread, phone/outbox.ts). The
// chat you write in and its Chief are kept on the phone each time they are read, so the chat can be drawn from them while
// the computer can't be asked (a reload without network); once it can again, they're read anew.
import { useEffect, useRef, type ReactNode } from "react";
import type { Route } from "../../router";
import { ChevronLeft } from "lucide-react";
import { Icon } from "../../web/Icon";
import { chatAgent, getChatThread, mainChat } from "../../api";
import { useData } from "../../lib/useData";
import { useItemChat } from "../../lib/waiting";
import { ChatSetup } from "../../pages/ChatPage";
import { ChatArchive } from "../chat/ChatArchive";
import { ChatThread, type WaitsFor } from "../chat/ChatThread";
import { useChatLive } from "../chat/useChat";
import { useWorkspace } from "../../lib/hosts";
import { goBack, watchSteps } from "./back";
import { rememberChat, useKeptChat } from "./outbox";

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

/** Back, to the step before when it is the web app's, else to the chat. HT-152: `to`, where it goes else (one thing open
 *  under Waiting for you: Waiting for you). */
export function BackButton({ to = { page: "chat" } }: { to?: Route | string }) {
  return (
    <button type="button" className="btn ghost icon-only" aria-label="Back" title="Back" onClick={() => goBack(to)}>
      <Icon icon={ChevronLeft} size={22} /></button>
  );
}

/** `id`: an earlier chat, to read; none: the one you write in. `item`: what the Chief asked that the address names
 *  (#/chat?item=<id>, where a push goes, HT-7): the chat it asked in opens at it, and the next message answers it. `archive`:
 *  Earlier chats (#/chats). `at`: a message the chat opens at, marked (HT-28: a search hit, from the side menu's Search chats
 *  and cards). For the chat you write in (HT-146): `menu`, ☰ at its top bar's left; `computer`, its title, the
 *  computer's name with ⌄; `places`, the Places bar under its text box. An earlier chat and Earlier chats have Back there,
 *  their title and no Places bar. `band`: the computer went offline while this was open (P13): the band at the island's
 *  top, the page under it at 50 % and every write disabled. HT-150: `notice`, the band of C6 (the phone offline) or C7 (the
 *  computer asleep) at the island's top, with the chat under it as it was; `waitsFor`, what a message written now waits
 *  for on the phone. */
export function PhoneChat({ id: named, item, at, archive = false, menu, computer, places, band, notice, waitsFor = null }: {
  id?: string; item?: string; at?: string; archive?: boolean; menu?: ReactNode; computer?: ReactNode; places?: ReactNode; band?: ReactNode;
  notice?: ReactNode; waitsFor?: WaitsFor | null;
}) {
  useEffect(() => { watchSteps(); }, []);
  const asked = useItemChat(named, item);
  const agent = useData(() => chatAgent().then((a) => ({ a })));
  const live = useChatLive();
  // HT-150: what the phone keeps of this computer's chat, for while the computer can't be asked
  const ws = useWorkspace();
  const host = ws.shown?.id ?? ws.selected ?? "";
  const kept = useKeptChat(host);
  const lead = agent.data?.a ?? (waitsFor ? kept?.agent ?? null : null);
  // The chat you write in, as on the Chat page: asked again once there is a Chief, and `why` it couldn't be had.
  const main = useData(() => mainChat().then((chat) => ({ withLead: !!lead, chat, why: "" })).catch((e) => ({ withLead: !!lead, chat: null, why: String(e) })), [!!lead]);
  const mainThread = main.data?.chat ?? null;
  // HT-150: while it waits, the chat you write in is the one kept when the computer can't say
  const mainId = mainThread?.id ?? (waitsFor ? kept?.thread ?? undefined : undefined);
  const mainKnown = !!mainId || !!main.data?.withLead;
  useEffect(() => { if (host && mainThread && agent.data?.a) rememberChat(host, mainThread.id, agent.data.a); }, [host, mainThread, agent.data]);
  // HT-150: back from offline or asleep, what couldn't be read then is read again
  const waited = useRef(waitsFor);
  useEffect(() => {
    const was = waited.current;
    waited.current = waitsFor;
    if (!was || waitsFor) return;
    if (agent.error || !agent.data) agent.reload();
    if (!main.data?.chat) main.reload();
  }, [waitsFor]); // eslint-disable-line react-hooks/exhaustive-deps
  const id = archive || asked.finding ? undefined : asked.id ?? mainId;
  const onMain = !!id && id === mainId;
  const readOnly = !!id && !!mainId && !onMain;
  const earlier = useData(() => (readOnly ? getChatThread(id!) : Promise.resolve(null)), [readOnly ? id : null]);
  const thread = onMain ? mainThread ?? undefined : earlier.data && earlier.data.id === id ? earlier.data : undefined;
  // the page stays the same element with the band or without, so the chat keeps its place and its draft under it
  const body = (inside: ReactNode) => (
    <div className="phone-island">
      {band}
      {notice}
      <div className={`phone-page${band ? " host-gone" : ""}`} inert={band ? true : undefined}>
        {/* HT-150: while it waits, the band says why the computer can't be asked; a read that failed doesn't */}
        {agent.error && !waitsFor && <div className="error-banner">{agent.error}</div>}
        {lead && mainKnown && main.data?.why && !waitsFor && <div className="error-banner" role="alert">{main.data.why}</div>}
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
        <ChatThread threadId={id} thread={thread} agent={lead} item={item} at={at} readOnly={readOnly} waitsFor={waitsFor} />
      ))}
      {!back && places}
    </>
  );
}
