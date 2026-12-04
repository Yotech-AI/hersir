// The web app's window (GA-396): only the Chief's chat, the app's own Chat page with its chats (#/chat, #/chat/<id> and
// #/chats), worked by your computer over the end-to-end encrypted session. Every other address, a card's included, says
// Open this on a computer. No sidebar and no other page. A computer that can't be reached shows why, with Try again.
// GA-398: under 600px wide the phone's layout (components/phone, design/hersir-phone.md): the chats' list, then one chat
// full screen with Back, kept above the keyboard.
import { useEffect, useState } from "react";
import { Monitor, MonitorOff, RotateCw, X } from "lucide-react";
import { useRoute } from "../router";
import { DrawerHost } from "../lib/drawers";
import { startHosts, useWorkspace } from "../lib/hosts";
import { isReachable } from "../lib/remote";
import { ON_A_COMPUTER } from "../lib/webApp";
import { ChatPage } from "../pages/ChatPage";
import { NEW_CHAT, PhoneChat, PhoneTopBar } from "../components/phone/PhoneChat";
import { PhoneOnComputer } from "../components/phone/PhoneOnComputer";
import { usePhoneLayout, useVisualViewport } from "../components/phone/usePhone";

/** Every place but the chat. */
export function OnComputer() {
  return (
    <>
      <div className="topbar"><div className="crumbs"><a href="#/chat">Chat</a></div></div>
      <div className="content host-only"><Monitor className="icon" /><p>{ON_A_COMPUTER}</p></div>
    </>
  );
}

/** The computer can't be reached now: its sentence, and Try again. `phone`: in the phone's top bar and island. */
function WebOffline({ name, message, retry, phone = false }: { name: string; message: string | null; retry: () => Promise<void>; phone?: boolean }) {
  const [busy, setBusy] = useState(false);
  const why = (
    <div className="content host-only" role="status"><MonitorOff className="icon" /><p>{message ?? `${name} is offline.`}</p>
      <button type="button" className="btn sm" disabled={busy} onClick={() => { setBusy(true); retry().catch(() => {}).finally(() => setBusy(false)); }}>
        <RotateCw className="icon" />Try again</button></div>
  );
  if (phone) return <><PhoneTopBar title="Chat" /><div className="phone-island">{why}</div></>;
  return (
    <>
      <div className="topbar"><div className="crumbs"><b>Chat</b></div></div>
      {why}
    </>
  );
}

/** `retry`: a new session with the computer the web app shows. `note`: a sentence for the web app's banner (a file that
 *  couldn't go up), and its way to close. */
export function WebApp({ retry, note, closeNote }: { retry: () => Promise<void>; note: string | null; closeNote: () => void }) {
  const route = useRoute();
  const ws = useWorkspace();
  useEffect(() => { startHosts(); }, []);
  const shown = ws.shown;
  const chat = route.page === "chat" || route.page === "chats";
  const cut = !!shown && !isReachable(shown.state);
  const phone = usePhoneLayout();
  useVisualViewport(phone);
  const banner = note && (
    <div className="error-banner" role="alert"><span>{note}</span>
      <button type="button" className="btn ghost sm icon-only" aria-label="Close" title="Close" onClick={closeNote}><X className="icon" /></button></div>
  );
  if (phone) {
    return (
      <div className="app side-closed web-app phone">
        {banner}
        {!chat ? <PhoneOnComputer route={route} host={shown?.name ?? null} />
          : cut && shown ? <WebOffline name={shown.name} message={shown.message} retry={retry} phone />
          : !shown ? null
          : <DrawerHost key={`${ws.selected ?? ""}:${ws.epoch}`}><PhoneChat id={route.id} archive={route.page === "chats"} /></DrawerHost>}
      </div>
    );
  }
  return (
    <div className="app side-closed web-app">
      <main className="main"><div className="page-island">
        {banner}
        {!chat ? <OnComputer />
          : cut && shown ? <WebOffline name={shown.name} message={shown.message} retry={retry} />
          : !shown ? null
          // a new session draws the chat again, so it reads everything from the computer anew
          : <DrawerHost key={`${ws.selected ?? ""}:${ws.epoch}`}><ChatPage id={route.id === NEW_CHAT ? undefined : route.id} archive={route.page === "chats"} youId="" /></DrawerHost>}
      </div></main>
    </div>
  );
}
