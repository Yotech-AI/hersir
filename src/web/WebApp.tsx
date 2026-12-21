// The web app's window (GA-396, GA-397): only the Chief's chat, the app's own Chat page (#/chat, the one chat you write
// in; #/chat/<id>, an earlier chat to read; #/chats, Earlier chats, HT-9), worked by the computer the top bar names over the
// end-to-end encrypted session. Every other address, a card's included, says Open this on a computer.
//
// A computer that can't be reached shows its offline page (P12), one that went offline while its chat was open keeps it
// under the band (P13), and a phone without network says No connection (S8).
//
// GA-398: under 600px wide the phone's layout (components/phone, design/hersir-phone.md): HT-10, the one chat full screen,
// kept above the keyboard. HT-146 (design/pwa-2/README.md, C8 to C10) gives it its shell (components/phone/PhoneShell):
// - the top bar: ☰ opens the side menu; the place's title in the middle, on the chat the computer's name with ⌄, which
//   opens Switch computer (C10); a page one level down (an earlier chat, Earlier chats, a card, Settings) has Back instead;
// - the Places bar under the text box: Chat, Waiting for you (#/waiting) with its count, and Board (#/board);
// - the side menu (C9): Search chats and cards, the latest earlier chats, All earlier chats, and you, which opens Settings.
// HT-151: a card's page (#/task/<id>) opens on the phone, where a card's block and its link in a chat go
// (components/phone/PhoneCardPage). Its changes and screenshots still say Open this on a computer.
// HT-153 (design/pwa-2/README.md, *The desktop app on the web*, step 1; B1, B2): the board on a phone, read-only
// (components/phone/PhoneBoard): the project picker in its top bar, a project's columns as tabs and its cards as rows
// (#/board, #/board/project/<id>); a card's page with its text, runs and comments, and a text box that asks the Chief about
// the card in the chat. Both read through lib/boardSource. At 600px and wider the board still opens on the computer.
// HT-152 (design/pwa-2/README.md, *The chat* 9; W1 to W3): Waiting for you is a place of its own on a phone
// (components/phone/PhoneWaiting): its list under ☰ and its title, and one thing open (#/waiting/<id>) one level down,
// with Back and no Places bar. At 600px and wider #/waiting and #/waiting/<id> are the chat, at that item.
//
// HT-138 (Teams, HT-d): a workspace's shared projects, read-only (teams/SharedBoard.tsx): #/ws/<id>/board[/<project id>]
// and #/ws/<id>/card/<KEY-n>, the desktop's board and card page beside the workspace's side, and on a phone HT-153's board
// and card page; Hersir Cloud's rows answer their reads (teams/cloud.ts). Only with TEAMS_ON.
//
// At 600px and wider the desktop's layout stays, with ☰ and the computer chip in its side tools: ☰ opens the same side menu,
// the chip Switch computer. HT-178: signed in means connected: Switch computer lists every computer of the account and is
// only a switcher (the account's list is read again as it opens), and the side menu has every computer's projects
// together, each with its computer's label (Projects.tsx). GA-400: Settings (#/settings, S6 and S7: notifications and this phone). HT-154: N1, Settings →
// Notifications (#/settings/notifications, with Back to Settings): the switches per kind the computer the chip shows has
// for this phone.
//
// HT-150 (design/pwa-2/README.md, *The chat* 5 and 6; C6 and C7): on a phone the chat stays while the phone is offline (the
// band No connection over it) or its computer sleeps (the band with Switch) or connects, once the phone has kept the chat
// (components/phone/outbox.ts); a message written then waits on the phone and goes by itself once both are back. S8 and
// the offline page (P12) show only where nothing is kept. A new session doesn't draw the chat again: it keeps its list and
// its place, and takes what changed (no epoch in DrawerHost's key; components/chat/useChat.ts); its other reads ask again
// (lib/session.ts), so a push's chat opened while the computer connected is found once it answers.
import { useEffect, useState, type CSSProperties, type ReactNode } from "react";
import { Monitor, X } from "lucide-react";
import { useRoute } from "../router";
import { DrawerHost } from "../lib/drawers";
import { leaveBand, select, startHosts, useWorkspace } from "../lib/hosts";
import { isReachable } from "../lib/remote";
import { ON_A_COMPUTER } from "../lib/webApp";
import { ChatPage } from "../pages/ChatPage";
import { HostBand, HostOffline } from "../components/HostOffline";
import { BackButton, PhoneChat, PhoneTopBar } from "../components/phone/PhoneChat";
import { PhoneOnComputer } from "../components/phone/PhoneOnComputer";
import { PhoneCardPage } from "../components/phone/PhoneCardPage";
import { PhoneBoard } from "../components/phone/PhoneBoard";
import { WaitingItem, WaitingList } from "../components/phone/PhoneWaiting";
import { watchSteps } from "../components/phone/back";
import { ComputerTitle, MenuButton, PLACE_NAMES, PlacesBar, SideMenu, placeOf, type Place } from "../components/phone/PhoneShell";
import { usePhoneLayout, useVisualViewport } from "../components/phone/usePhone";
import { useKeptChat } from "../components/phone/outbox";
import type { WaitsFor } from "../components/chat/ChatThread";
import { AsleepBand, HostChip, NoConnection, OfflineBand, SwitchComputer } from "./screens";
import { AllProjects } from "./Projects";
import { Icon } from "./Icon";
import { NotificationKinds, WebSettings, type SettingsModel } from "./WebSettings";
import type { WebDevice } from "./device";
import { TEAMS_ON } from "../lib/teams";
import { useWebPlace } from "./teams/route";
import { useWorkspaces } from "./teams/store";
import { AccountPage, AccountRows, AccountSide, TAB_NAMES } from "./teams/Account";
import { MakeAsk, WorkspacePage, WorkspaceSide, placesOf } from "./teams/Workspace";
import { WorkspacesMenu, WsChip, switcherWorkspaces } from "./teams/Shell";
import { SharedPhoneBoard, SharedPhoneCard } from "./teams/SharedBoard";

/** Every place but the chat. */
export function OnComputer() {
  return (
    <>
      <div className="topbar"><div className="crumbs"><a href="#/chat">Chat</a></div></div>
      <div className="content host-only"><Icon icon={Monitor} /><p>{ON_A_COMPUTER}</p></div>
    </>
  );
}

/** `retry`: new sessions with the computers. `refresh` (HT-178): the account's computers read again (Switch computer
 *  opens). `note`: a sentence for the web app's banner (a file that couldn't go up, an old pairing link), and its way to
 *  close. `online`: whether the phone has network. `settings`: what Settings works with (GA-400); without it #/settings
 *  is a place for a computer. */
export function WebApp({ retry, refresh = () => {}, note, closeNote, online = true, settings = null, device = null }: {
  retry: () => Promise<void>; refresh?: () => void; note: string | null; closeNote: () => void; online?: boolean; settings?: SettingsModel | null;
  /** HT-137: the signed-in device, for the account's and the workspaces' calls to Hersir Cloud. */
  device?: WebDevice | null;
}) {
  const route = useRoute();
  const ws = useWorkspace();
  // what is open over the page: the side menu (C9) or Switch computer (C10)
  const [sheet, setSheet] = useState<"menu" | "computers" | null>(null);
  useEffect(() => { startHosts(); }, []);
  // a page left open under the band goes on to the offline page at the next place; a sheet closes there
  useEffect(() => { leaveBand(); setSheet(null); }, [route]);
  // HT-137: the account's pages and a workspace's (teams/route.ts), which the app's router takes for the chat
  const webPlace = useWebPlace();
  const teams = useWorkspaces();
  const [making, setMaking] = useState(false);
  const accountPlace = device && webPlace?.kind === "account" ? webPlace : null;
  const wsPlace = device && TEAMS_ON && webPlace?.kind === "ws" ? webPlace : null;
  const currentWs = wsPlace ? teams.list?.find((w) => w.id === wsPlace.id) ?? null : null;
  useEffect(() => { setSheet(null); }, [webPlace?.kind, wsPlace?.id, wsPlace?.place, accountPlace?.tab]);
  const phone = usePhoneLayout();
  useVisualViewport(phone);
  // Back on a phone goes a step back when there is one of the web app's: counted from the first place it opens at
  useEffect(() => { if (phone) watchSteps(); }, [phone]);
  const shown = ws.shown;
  // #/waiting is the chat at 600px and wider, where Waiting for you is at its end
  const chat = route.page === "chat" || route.page === "chats" || (route.page === "waiting" && !phone);
  const inSettings = route.page === "settings" && !!settings;
  const cut = !!shown && !isReachable(shown.state);
  const band = cut && shown && ws.went?.hostId === shown.id ? ws.went : null;
  const gone = !!band && online && !inSettings;
  // the computer can be asked: what waits, its earlier chats, the search
  const ask = !!shown && online && !cut;
  const session = `${ws.selected ?? ""}:${ws.epoch}`;
  // HT-150: the chat is drawn again only for another computer, not for a new session with the same one
  const chatKey = ws.selected ?? "";
  // HT-150 (C6, C7): what the phone kept of this computer's chat; with it the chat stays while the phone is offline or the
  // computer sleeps or connects, and a message written then waits on the phone
  const kept = useKeptChat(shown?.id ?? ws.selected);
  const asleep = online && shown?.state === "offline";
  const keepChat = phone && route.page === "chat" && !inSettings && !!shown && !!kept?.thread && !!kept.agent
    && (!online || asleep || shown.state === "connecting");
  const waitsFor: WaitsFor | null = !keepChat ? null : !online ? "connection" : "computer";
  const closeSheet = () => setSheet(null);
  // HT-178: Switch computer shows each computer as the account has it now
  const openComputers = () => { refresh(); setSheet("computers"); };
  // HT-178: a project of any computer: that computer, then its board on a phone (its chat at 600px and wider, where the
  // board opens on the computer)
  const openProject = (hostId: string, projectId: string) => {
    closeSheet();
    if (hostId !== ws.selected) void select(hostId);
    location.hash = phone ? `#/board/project/${encodeURIComponent(projectId)}` : "#/chat";
  };
  const projectsMenu = <AllProjects hosts={ws.hosts} onPick={openProject} />;
  const banner = note && (
    <div className="error-banner" role="alert"><span>{note}</span>
      <button type="button" className="btn ghost sm icon-only" aria-label="Close" title="Close" onClick={closeNote}><Icon icon={X} /></button></div>
  );
  const noConnection = <NoConnection hosts={ws.hosts.map((h) => h.name)} onRetry={() => { void retry().catch(() => {}); }} />;
  const away = !!accountPlace || !!wsPlace;
  const teamsMenu = TEAMS_ON && device && (teams.list?.length ?? 0) > 0 ? (
    <WorkspacesMenu list={teams.list ?? []} current={wsPlace?.id ?? null} place={wsPlace?.place ?? null} onClose={closeSheet} onMake={() => setMaking(true)} />
  ) : null;
  const sheets = (
    <>
      {sheet === "menu" && <SideMenu you={settings ? settings.account ?? settings.phone : null} ask={ask} inSettings={inSettings} onClose={closeSheet}
        extra={<>{teamsMenu}{projectsMenu}</>} />}
      {sheet === "computers" && (
        <SwitchComputer hosts={ws.hosts} selected={ws.selected} onClose={closeSheet}
          onPick={(id) => { if (away) location.hash = "#/chat"; if (id !== ws.selected) void select(id); }}
          workspaces={TEAMS_ON && device ? switcherWorkspaces(teams.list ?? [], wsPlace?.id ?? null, () => setMaking(true)) : null} />
      )}
      {making && device && <MakeAsk d={device} onCancel={() => setMaking(false)} />}
    </>
  );
  // HT-154: N1, one level down from Settings, for the computer the chip shows
  const kindsPage = inSettings && settings && route.id === "notifications" && shown
    ? <NotificationKinds key={shown.id} kinds={settings.kinds} host={shown.name} hostId={shown.id} /> : null;
  const settingsPage = inSettings && settings && (kindsPage
    || <>{device && <AccountRows />}<WebSettings model={settings} hosts={ws.hosts.map((h) => h.name)} host={shown?.name ?? null} /></>);
  const accountModel = device && { d: device, phone, hosts: ws.hosts.map((h) => h.name) };
  /** A workspace's page, or why it can't show. */
  const wsInside = wsPlace && device && (currentWs ? <WorkspacePage key={`${currentWs.id}:${wsPlace.place}`} d={device} w={currentWs} place={wsPlace.place} item={wsPlace.item} />
    : <div className="content host-only" role="status"><p>{teams.list === null ? (teams.error ?? "Reading your workspaces…")
      : "This workspace isn't in your list any more: you left it, or were removed."}</p>{teams.list !== null && <a className="btn" href="#/chat">Open the chat</a>}</div>);
  const wsTitle = wsPlace && currentWs ? placesOf(currentWs).find((p) => p.place === wsPlace.place)?.label ?? currentWs.name : "Workspace";
  if (phone) {
    const menu = <MenuButton open={sheet === "menu"} onOpen={() => setSheet("menu")} />;
    const computer = shown && <ComputerTitle name={shown.name} open={sheet === "computers"} onOpen={openComputers} asleep={asleep} />;
    // the place this address is; a new session asks the computer what waits anew
    const place: Place | null = placeOf(route);
    const places = (p: Place) => <PlacesBar key={session} place={p} ask={ask} />;
    /** A place's top bar, its island and the Places bar under it. */
    const atPlace = (p: Place, inside: ReactNode) => (
      <><PhoneTopBar left={menu} title={p === "chat" ? computer || PLACE_NAMES.chat : PLACE_NAMES[p]} />
        <div className="phone-island">{inside}</div>{places(p)}</>
    );
    // the chat, the same element in each branch that draws it, so it keeps its list, its place and its draft
    const notice = !keepChat || !shown ? null : !online ? <OfflineBand />
      : asleep ? <AsleepBand host={shown.name} since={shown.offlineSince ?? null} onSwitch={openComputers} /> : null;
    const theChat = shown && (
      <DrawerHost key={chatKey}>
        <PhoneChat id={route.id} item={route.item} at={route.at} archive={route.page === "chats"} menu={menu} computer={computer} places={places("chat")}
          band={!keepChat && gone && band ? <HostBand host={shown} at={band.at} /> : null} notice={notice} waitsFor={waitsFor} />
      </DrawerHost>
    );
    return (
      <div className="app side-closed web-app phone">
        {banner}
        {accountPlace && accountModel ? <><PhoneTopBar left={<BackButton />} title={TAB_NAMES[accountPlace.tab]} />
          <div className="phone-island"><div className="content"><AccountPage tab={accountPlace.tab} model={accountModel} back={accountPlace.back} /></div></div></>
          // HT-138 (B1, B2 for a workspace): its board and a card of it, each with its own top bar
          : wsPlace && currentWs && wsPlace.place === "board" ? <SharedPhoneBoard key={currentWs.id} w={currentWs} project={wsPlace.item} menu={menu} />
          : wsPlace && currentWs && wsPlace.place === "card" && wsPlace.item ? <SharedPhoneCard key={`${currentWs.id}:${wsPlace.item}`} w={currentWs} id={wsPlace.item} />
          : wsPlace ? <><PhoneTopBar left={menu} title={wsTitle} /><div className="phone-island tm-phone-ws">{wsInside}</div></>
          : inSettings ? <><PhoneTopBar left={<BackButton to={kindsPage ? { page: "settings" } : undefined} />} title={kindsPage ? "Notifications" : "Settings"} />
            <div className="phone-island"><div className="content">{settingsPage}</div></div></>
          : keepChat ? theChat
          : !online ? (place ? atPlace(place, noConnection) : <><PhoneTopBar left={<BackButton to={route.page === "waiting" ? { page: "waiting" } : undefined} />}
            title={route.page === "chats" ? "Earlier chats" : ""} /><div className="phone-island">{noConnection}</div></>)
          : place === "waiting" ? atPlace("waiting", cut && shown ? <HostOffline host={shown} bar={false} /> : <WaitingList key={session} ask={ask} host={shown?.name ?? null} />)
          // HT-152 (W2): one thing open under Waiting for you, one level down
          : route.page === "waiting" && route.item ? (cut && shown
            ? <><PhoneTopBar left={<BackButton to={{ page: "waiting" }} />} title={shown.name} /><div className="phone-island"><HostOffline host={shown} bar={false} /></div></>
            : <WaitingItem key={`${session}:${route.item}`} id={route.item} ask={ask} />)
          // HT-153 (B1): the board, read-only, with its own top bar (the project picker)
          : place === "board" ? (cut && shown ? atPlace("board", <HostOffline host={shown} bar={false} />)
            : <PhoneBoard project={route.project} ask={ask} host={shown?.name ?? null} menu={menu} places={places("board")} />)
          : route.page === "task" && route.id && !route.view && shown ? (cut && !band
            ? <><PhoneTopBar left={<BackButton />} title={shown.name} /><div className="phone-island"><HostOffline host={shown} bar={false} /></div></>
            : <PhoneCardPage key={route.id} id={route.id} />)
          : !chat ? <PhoneOnComputer route={route} host={shown?.name ?? null} />
          : cut && shown && !band ? (place === "chat" ? atPlace("chat", <HostOffline host={shown} bar={false} />)
            : <><PhoneTopBar left={<BackButton />} title={shown.name} /><div className="phone-island"><HostOffline host={shown} bar={false} /></div></>)
          : theChat || null}
        {sheets}
      </div>
    );
  }
  if (wsPlace) {
    const chip = <WsChip w={currentWs} open={sheet === "computers"} onOpen={openComputers} />;
    return (
      <div className={`app web-app${currentWs ? "" : " side-closed"}`}>
        {currentWs && <WorkspaceSide w={currentWs} place={wsPlace.place} item={wsPlace.item} switcher={chip} />}
        {!currentWs && <div className="side-tools web-side-tools">{chip}</div>}
        <main className="main"><div className="page-island tm-island">{banner}{wsInside}</div></main>
        {sheets}
      </div>
    );
  }
  if (accountPlace && accountModel) {
    const top = <><MenuButton open={sheet === "menu"} onOpen={() => setSheet("menu")} />
      {shown && <HostChip host={online ? shown : { ...shown, state: "offline" }} onOpen={openComputers} />}</>;
    return (
      <div className="app web-app">
        <AccountSide tab={accountPlace.tab} top={top} />
        <main className="main"><div className="page-island tm-island">{banner}
          <div className="topbar"><div className="crumbs"><a href="#/settings">Settings</a><span className="sep">/</span><b>{TAB_NAMES[accountPlace.tab]}</b></div></div>
          <div className="ws-page"><AccountPage tab={accountPlace.tab} model={accountModel} back={accountPlace.back} /></div>
        </div></main>
        {sheets}
      </div>
    );
  }
  return (
    <div className="app side-closed web-app" style={{ "--side-tools": "88px" } as CSSProperties}>
      <div className="side-tools web-side-tools">
        <MenuButton open={sheet === "menu"} onOpen={() => setSheet("menu")} />
        {shown && <HostChip host={online ? shown : { ...shown, state: "offline" }} onOpen={openComputers} />}
      </div>
      <main className="main">{gone && band && shown && <HostBand host={shown} at={band.at} />}
        <div className={`page-island${gone ? " host-gone" : ""}`} inert={gone ? true : undefined}>
          {banner}
          {!online ? noConnection
            : inSettings ? <><div className="topbar"><div className="crumbs"><a href="#/chat">Chat</a><span className="sep">/</span>
              {kindsPage ? <><a href="#/settings">Settings</a><span className="sep">/</span><span>Notifications</span></> : <span>Settings</span>}</div></div>
              <div className="content">{settingsPage}</div></>
            : !chat ? <OnComputer />
            : cut && shown && !band ? <HostOffline host={shown} />
            : !shown ? null
            // HT-150: a new session keeps the chat, which takes what changed since
            : <DrawerHost key={chatKey}><ChatPage id={route.id} item={route.item} archive={route.page === "chats"} youId="" /></DrawerHost>}
        </div></main>
      {sheets}
    </div>
  );
}
