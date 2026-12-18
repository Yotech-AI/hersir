// The web app's window (GA-396, GA-397): only the Chief's chat, the app's own Chat page (#/chat, the one chat you write
// in; #/chat/<id>, an earlier chat to read; #/chats, Earlier chats, HT-9), worked by the computer the chip shows over the
// end-to-end encrypted session. Every other address, a card's included, says Open this on a computer.
//
// GA-397 (GA-321): the computer chip at the top bar's left opens the switcher (P3's YOUR COMPUTERS), which picks whose
// Chief the chat shows, and Pair with a computer. A computer that can't be reached shows its offline page (P12), one that
// went offline while its chat was open keeps it under the band (P13), and a phone without network says No connection (S8).
//
// GA-398: under 600px wide the phone's layout (components/phone, design/hersir-phone.md): HT-10, the one chat full screen,
// kept above the keyboard. There the chip is at the left of the chat's top bar (an earlier chat and Earlier chats have Back
// there), and P12, P13 and S8 are drawn in the phone's top bar and island.
//
// GA-400: Settings (#/settings, S6 and S7: notifications and this phone), from the menu the chip opens, which also has Chat.
import { useEffect, useState, type CSSProperties } from "react";
import { Monitor, X } from "lucide-react";
import { useRoute } from "../router";
import { DrawerHost } from "../lib/drawers";
import { leaveBand, select, startHosts, useWorkspace } from "../lib/hosts";
import { isReachable } from "../lib/remote";
import { ON_A_COMPUTER } from "../lib/webApp";
import { ChatPage } from "../pages/ChatPage";
import { HostBand, HostOffline } from "../components/HostOffline";
import { PhoneChat, PhoneTopBar } from "../components/phone/PhoneChat";
import { PhoneOnComputer } from "../components/phone/PhoneOnComputer";
import { usePhoneLayout, useVisualViewport } from "../components/phone/usePhone";
import { HostChip, HostSwitcher, NoConnection } from "./screens";
import { Icon } from "./Icon";
import { WebSettings, type SettingsModel } from "./WebSettings";

/** Every place but the chat. */
export function OnComputer() {
  return (
    <>
      <div className="topbar"><div className="crumbs"><a href="#/chat">Chat</a></div></div>
      <div className="content host-only"><Icon icon={Monitor} /><p>{ON_A_COMPUTER}</p></div>
    </>
  );
}

/** `retry`: new sessions with the computers. `note`: a sentence for the web app's banner (a file that couldn't go up, a
 *  computer that removed this phone), and its way to close. `online`: whether the phone has network. `onPair`: S3.
 *  `settings`: what Settings works with (GA-400); without it #/settings is a place for a computer. */
export function WebApp({ retry, note, closeNote, online = true, onPair = () => {}, settings = null }: {
  retry: () => Promise<void>; note: string | null; closeNote: () => void; online?: boolean; onPair?: () => void; settings?: SettingsModel | null;
}) {
  const route = useRoute();
  const ws = useWorkspace();
  const [menu, setMenu] = useState(false);
  useEffect(() => { startHosts(); }, []);
  // a page left open under the band goes on to the offline page at the next place
  useEffect(() => { leaveBand(); }, [route]);
  const phone = usePhoneLayout();
  useVisualViewport(phone);
  const shown = ws.shown;
  const chat = route.page === "chat" || route.page === "chats";
  const inSettings = route.page === "settings" && !!settings;
  const cut = !!shown && !isReachable(shown.state);
  const band = cut && shown && ws.went?.hostId === shown.id ? ws.went : null;
  const gone = !!band && online && !inSettings;
  // without network the chip shows the offline mark: no computer can be reached (S8)
  const chip = shown && <HostChip host={online ? shown : { ...shown, state: "offline" }} onOpen={() => setMenu(true)} />;
  const banner = note && (
    <div className="error-banner" role="alert"><span>{note}</span>
      <button type="button" className="btn ghost sm icon-only" aria-label="Close" title="Close" onClick={closeNote}><Icon icon={X} /></button></div>
  );
  const noConnection = <NoConnection hosts={ws.hosts.map((h) => h.name)} onRetry={() => { void retry().catch(() => {}); }} />;
  const switcher = menu && (
    <HostSwitcher hosts={ws.hosts} selected={ws.selected} onPick={(id) => { if (id !== ws.selected) void select(id); }} onPair={onPair}
      onClose={() => setMenu(false)} place={inSettings ? "settings" : chat ? "chat" : null} />
  );
  const settingsPage = inSettings && settings && <WebSettings model={settings} hosts={ws.hosts.map((h) => h.name)} />;
  if (phone) {
    return (
      <div className="app side-closed web-app phone">
        {banner}
        {!online ? <><PhoneTopBar left={chip} title={inSettings ? "Settings" : "Chat"} /><div className="phone-island">{noConnection}</div></>
          : inSettings ? <><PhoneTopBar left={chip} title="Settings" /><div className="phone-island"><div className="content">{settingsPage}</div></div></>
          : !chat ? <PhoneOnComputer route={route} host={shown?.name ?? null} />
          : cut && shown && !band ? <><PhoneTopBar left={chip} title={shown.name} /><div className="phone-island"><HostOffline host={shown} onAddComputer={onPair} bar={false} /></div></>
          : !shown ? null
          // a new session draws the chat again, so it reads everything from the computer anew
          : <DrawerHost key={`${ws.selected ?? ""}:${ws.epoch}`}>
            <PhoneChat id={route.id} item={route.item} archive={route.page === "chats"} chip={chip} band={gone && band ? <HostBand host={shown} at={band.at} /> : null} />
          </DrawerHost>}
        {switcher}
      </div>
    );
  }
  return (
    <div className="app side-closed web-app" style={{ "--side-tools": "44px" } as CSSProperties}>
      {shown && <div className="side-tools web-side-tools">{chip}</div>}
      <main className="main">{gone && band && shown && <HostBand host={shown} at={band.at} />}
        <div className={`page-island${gone ? " host-gone" : ""}`} inert={gone ? true : undefined}>
          {banner}
          {!online ? noConnection
            : inSettings ? <><div className="topbar"><div className="crumbs"><span>Settings</span></div></div><div className="content">{settingsPage}</div></>
            : !chat ? <OnComputer />
            : cut && shown && !band ? <HostOffline host={shown} onAddComputer={onPair} />
            : !shown ? null
            // a new session draws the chat again, so it reads everything from the computer anew
            : <DrawerHost key={`${ws.selected ?? ""}:${ws.epoch}`}><ChatPage id={route.id} item={route.item} archive={route.page === "chats"} youId="" /></DrawerHost>}
        </div></main>
      {switcher}
    </div>
  );
}
