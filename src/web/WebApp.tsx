// The web app's window (GA-396, GA-397): only the Chief's chat, the app's own Chat page with its chats (#/chat,
// #/chat/<id> and #/chats), worked by the computer the chip shows over the end-to-end encrypted session. Every other
// address, a card's included, says Open this on a computer.
//
// GA-397 (GA-321): the computer chip at the top bar's left opens the switcher (P3's YOUR COMPUTERS), which picks whose
// Chief the chat shows, and Pair with a computer. A computer that can't be reached shows its offline page (P12), one that
// went offline while its chat was open keeps it under the band (P13), and a phone without network says No connection (S8).
import { useEffect, useState, type CSSProperties } from "react";
import { Monitor, X } from "lucide-react";
import { useRoute } from "../router";
import { DrawerHost } from "../lib/drawers";
import { leaveBand, select, startHosts, useWorkspace } from "../lib/hosts";
import { isReachable } from "../lib/remote";
import { ON_A_COMPUTER } from "../lib/webApp";
import { ChatPage } from "../pages/ChatPage";
import { HostBand, HostOffline } from "../components/HostOffline";
import { HostChip, HostSwitcher, NoConnection } from "./screens";

/** Every place but the chat. */
export function OnComputer() {
  return (
    <>
      <div className="topbar"><div className="crumbs"><a href="#/chat">Chat</a></div></div>
      <div className="content host-only"><Monitor className="icon" /><p>{ON_A_COMPUTER}</p></div>
    </>
  );
}

/** `retry`: new sessions with the computers. `note`: a sentence for the web app's banner (a file that couldn't go up, a
 *  computer that removed this phone), and its way to close. `online`: whether the phone has network. `onPair`: S3. */
export function WebApp({ retry, note, closeNote, online = true, onPair = () => {} }: {
  retry: () => Promise<void>; note: string | null; closeNote: () => void; online?: boolean; onPair?: () => void;
}) {
  const route = useRoute();
  const ws = useWorkspace();
  const [menu, setMenu] = useState(false);
  useEffect(() => { startHosts(); }, []);
  // a page left open under the band goes on to the offline page at the next place
  useEffect(() => { leaveBand(); }, [route]);
  const shown = ws.shown;
  const chat = route.page === "chat" || route.page === "chats";
  const cut = !!shown && !isReachable(shown.state);
  const band = cut && shown && ws.went?.hostId === shown.id ? ws.went : null;
  return (
    <div className="app side-closed web-app" style={{ "--side-tools": "44px" } as CSSProperties}>
      {shown && <div className="side-tools web-side-tools"><HostChip host={online ? shown : { ...shown, state: "offline" }} onOpen={() => setMenu(true)} /></div>}
      <main className="main">{band && shown && online && <HostBand host={shown} at={band.at} />}
        <div className={`page-island${band && online ? " host-gone" : ""}`} inert={band && online ? true : undefined}>
          {note && (
            <div className="error-banner" role="alert"><span>{note}</span>
              <button type="button" className="btn ghost sm icon-only" aria-label="Close" title="Close" onClick={closeNote}><X className="icon" /></button></div>
          )}
          {!online ? <NoConnection hosts={ws.hosts.map((h) => h.name)} onRetry={() => { void retry().catch(() => {}); }} />
            : !chat ? <OnComputer />
            : cut && shown && !band ? <HostOffline host={shown} onAddComputer={onPair} />
            : !shown ? null
            // a new session draws the chat again, so it reads everything from the computer anew
            : <DrawerHost key={`${ws.selected ?? ""}:${ws.epoch}`}><ChatPage id={route.id} archive={route.page === "chats"} youId="" /></DrawerHost>}
        </div></main>
      {menu && <HostSwitcher hosts={ws.hosts} selected={ws.selected} onPick={(id) => { if (id !== ws.selected) void select(id); }} onPair={onPair}
        onClose={() => setMenu(false)} />}
    </div>
  );
}
