// The shell every place sits in on a phone (HT-146; design/pwa-2/README.md, *What the frames show that isn't a screen of its
// own*, C8 to C10 and the part Places). The top bar, 48 high under the phone's status bar on page: ☰ on the left opens the
// side menu, the place's title in the middle, and on the chat the computer's name with ⌄, which opens Switch computer. A page
// one level down (Earlier chats, an earlier chat, a card, Settings) has Back there instead and no Places bar.
//
// The Places bar, 52 high under the text box on page: Chat, Waiting for you with its count and Board, three 22 px icons
// without labels (open point 8), each named for screen readers; the current one on a raised-2 pill. It hides while the
// keyboard is up (html.kb-open, usePhone's useVisualViewport).
//
// The side menu (C9), a sheet on float from the left: Search chats and cards, the four latest earlier chats and All earlier
// chats, and at its foot you, which opens Settings. More places can go in it later (Teams, HT-137) between the search and you.
import { Fragment, useEffect, useRef, useState, type CSSProperties, type PointerEvent, type ReactNode, type RefObject } from "react";
import { ChevronDown, ChevronRight, Hourglass, Menu, MessageCircle, Search, SquareKanban, type LucideIcon } from "lucide-react";
import { Icon } from "../../web/Icon";
import { StatusDot } from "../../web/StatusDot";
import { listChatThreads, mainChat, search } from "../../api";
import { href, type Route } from "../../router";
import { useData } from "../../lib/useData";
import { useWaiting } from "../../lib/waiting";
import type { SearchMatch } from "../../types";

/** The three places a phone moves between with the Places bar. */
export type Place = "chat" | "waiting" | "board";

/** Each place's name: what screen readers say for its icon, and the top bar's title on Waiting for you and the board. */
export const PLACE_NAMES: Record<Place, string> = { chat: "Chat", waiting: "Waiting for you", board: "Board" };

const PLACES: { place: Place; route: Route; icon: LucideIcon }[] = [
  { place: "chat", route: { page: "chat" }, icon: MessageCircle },
  { place: "waiting", route: { page: "waiting" }, icon: Hourglass },
  { place: "board", route: { page: "board" }, icon: SquareKanban },
];

/** The place an address is, when it is one of the three; null for a page one level down. The board is #/board and #/tasks;
 *  the chat is the one you write in (an earlier chat, #/chat/<id>, is one level down: PhoneChat knows which that is). */
export function placeOf(r: Route): Place | null {
  if (r.page === "chat" && !r.id) return "chat";
  if (r.page === "waiting") return "waiting";
  if ((r.page === "board" || r.page === "tasks") && !r.project) return "board";
  return null;
}

/** How Waiting's count reads: up to 99, then 99+. */
export const countText = (n: number): string => (n > 99 ? "99+" : String(n));

/** The name screen readers say for Waiting's icon: the place, and how many wait. */
export const waitingName = (n: number): string => (n > 0 ? `${PLACE_NAMES.waiting}: ${n}` : PLACE_NAMES.waiting);

/** ☰: opens the side menu. */
export function MenuButton({ open, onOpen }: { open: boolean; onOpen: () => void }) {
  return (
    <button type="button" className="btn ghost icon-only phone-menu-btn" aria-label="Menu" title="Menu" aria-haspopup="dialog"
      aria-expanded={open} onClick={onOpen}><Icon icon={Menu} size={22} /></button>
  );
}

/** On the chat, the top bar's title: the computer the chat works on, with ⌄, which opens Switch computer. */
export function ComputerTitle({ name, open, onOpen }: { name: string; open: boolean; onOpen: () => void }) {
  return (
    <button type="button" className="phone-computer" aria-haspopup="dialog" aria-expanded={open} aria-label={`${name}. Switch computer`}
      title="Switch computer" onClick={onOpen}>
      <span className="phone-computer-name">{name}</span><Icon icon={ChevronDown} size={16} />
    </button>
  );
}

/** The Places bar. `place`: the current one. `ask`: whether the computer can be asked what waits (Waiting's count). */
export function PlacesBar({ place, ask }: { place: Place; ask: boolean }) {
  const waits = useWaiting(ask);
  const n = ask ? waits?.length ?? 0 : 0;
  return (
    <nav className="places" aria-label="Places">
      {PLACES.map((p) => {
        const on = p.place === place;
        const name = p.place === "waiting" ? waitingName(n) : PLACE_NAMES[p.place];
        return (
          <a key={p.place} className={`place${on ? " on" : ""}`} href={href(p.route)} aria-label={name} title={name} aria-current={on ? "page" : undefined}
            data-place={p.place}>
            <Icon icon={p.icon} size={22} />
            {p.place === "waiting" && n > 0 && <span className="place-count" aria-hidden="true"><StatusDot status="needs" />{countText(n)}</span>}
          </a>
        );
      })}
    </nav>
  );
}

/** A sheet's keys and focus: Escape closes it; it takes the focus when it opens (the first of `first` it has, else the
 *  panel) and gives it back to what had it when it closes. `onClose` may be a new function on every render. */
function useSheet(panel: RefObject<HTMLElement | null>, onClose: () => void, first: readonly string[] = []) {
  const close = useRef(onClose);
  close.current = onClose;
  useEffect(() => {
    const opener = typeof document !== "undefined" ? (document.activeElement as HTMLElement | null) : null;
    const key = (e: KeyboardEvent) => { if (e.key === "Escape") { e.stopPropagation(); close.current(); } };
    window.addEventListener("keydown", key);
    const p = panel.current;
    const to = first.map((f) => p?.querySelector<HTMLElement>(f)).find(Boolean) ?? p;
    to?.focus();
    return () => { window.removeEventListener("keydown", key); opener?.focus?.(); };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once, when the sheet opens
  }, []);
}

/** A sheet from the bottom on float (C10): its grabber, which drags it down to close it, and its title; a tap beside it
 *  closes it, as Escape does. `first`: what takes the focus when it opens, the first of them it has. `role` "alertdialog"
 *  and `describedBy` (its text's id): a sheet that asks before something that can't be undone (S2, Sign out). */
export function BottomSheet({ title, onClose, first, role = "dialog", describedBy, children }: {
  title: string; onClose: () => void; first?: readonly string[]; role?: "dialog" | "alertdialog"; describedBy?: string; children: ReactNode;
}) {
  const panel = useRef<HTMLDivElement>(null);
  useSheet(panel, onClose, first);
  const drag = useRef<{ y: number; by: number } | null>(null);
  const [by, setBy] = useState(0);
  const down = (e: PointerEvent<HTMLDivElement>) => {
    drag.current = { y: e.clientY, by: 0 };
    e.currentTarget.setPointerCapture?.(e.pointerId);
  };
  const move = (e: PointerEvent<HTMLDivElement>) => {
    if (!drag.current) return;
    drag.current.by = Math.max(0, e.clientY - drag.current.y);
    setBy(drag.current.by);
  };
  // dragged down by more than a row: it closes; less, and it goes back up
  const up = () => { const far = (drag.current?.by ?? 0) > 64; drag.current = null; setBy(0); if (far) onClose(); };
  const style: CSSProperties | undefined = by ? { transform: `translateY(${by}px)`, transition: "none" } : undefined;
  return (
    <div className="web-scrim sheet-scrim" onClick={onClose}>
      <div ref={panel} className="sheet" role={role} aria-modal="true" aria-labelledby="sheet-title" aria-describedby={describedBy} tabIndex={-1} style={style}
        onClick={(e) => e.stopPropagation()}>
        <div className="sheet-head" onPointerDown={down} onPointerMove={move} onPointerUp={up} onPointerCancel={up}>
          <span className="sheet-grabber" aria-hidden="true" />
          <h2 id="sheet-title" className="sheet-title">{title}</h2>
        </div>
        {children}
      </div>
    </div>
  );
}

/** How long typing pauses before the search runs. */
const PAUSE_MS = 250;
/** How many earlier chats the side menu shows. */
export const LATEST = 4;

/** The four latest earlier chats: the newest chats but the one you write in. */
async function latestEarlier() {
  const [threads, main] = await Promise.all([listChatThreads(LATEST + 1), mainChat().catch(() => null)]);
  return threads.filter((t) => t.id !== main?.id).slice(0, LATEST);
}

/** A hit's snippet with its matches marked. */
function Snippet({ hit }: { hit: SearchMatch }) {
  const parts: ReactNode[] = [];
  let at = 0;
  hit.ranges.forEach(([a, b], i) => {
    if (a > at) parts.push(<Fragment key={`t${i}`}>{hit.snippet.slice(at, a)}</Fragment>);
    parts.push(<mark key={`m${i}`}>{hit.snippet.slice(a, b)}</mark>);
    at = b;
  });
  if (at < hit.snippet.length) parts.push(<Fragment key="end">{hit.snippet.slice(at)}</Fragment>);
  return <>{parts}</>;
}

/** Where a hit opens: a message in its chat, at the message; a card at its page. */
function hitRoute(h: SearchMatch): Route | null {
  if (h.kind === "message") return h.earlier ? { page: "chat", id: h.threadId, at: h.id } : { page: "chat", at: h.id };
  if (h.kind === "card") return { page: "task", id: h.identifier };
  return null;
}

/** What Search chats and cards found for `query`: the messages' chats, then the cards. */
function Found({ query, ask, onGo }: { query: string; ask: boolean; onGo: () => void }) {
  const found = useData(() => (ask ? search(query, "all", null, 5).then((r) => ({ query, r })) : Promise.resolve(null)), [ask, query], { counts: false });
  const r = found.data?.query === query ? found.data.r : null;
  if (!ask) return <p className="menu-note">Search works while the computer is on.</p>;
  if (found.error) return <p className="menu-note" role="alert">{found.error}</p>;
  if (!r) return <p className="menu-note" role="status">Searching…</p>;
  const groups = r.groups.filter((g) => g.scope === "messages" || g.scope === "cards");
  if (groups.every((g) => g.hits.length === 0)) return <p className="menu-note" role="status">Nothing matches “{query}”.</p>;
  return (
    <>
      {groups.map((g) => g.hits.length > 0 && (
        <section key={g.scope} className="menu-group" aria-label={g.scope === "messages" ? "Chats" : "Cards"}>
          <h3 className="menu-head">{g.scope === "messages" ? "Chats" : "Cards"}</h3>
          <ul className="menu-list">
            {g.hits.map((h) => {
              const to = hitRoute(h);
              if (!to) return null;
              return (
                <li key={h.kind === "card" ? `c${h.id}` : h.kind === "message" ? `m${h.id}` : ""}>
                  <a className="menu-row two" href={href(to)} onClick={onGo}>
                    {h.kind === "card"
                      ? <span className="menu-row-title"><span className="id">{h.identifier}</span> {h.title}</span>
                      : <span className="menu-row-title">{h.kind === "message" ? h.threadTitle || "Chat" : ""}</span>}
                    {h.kind === "message" && <span className="menu-row-line"><Snippet hit={h} /></span>}
                  </a>
                </li>
              );
            })}
          </ul>
        </section>
      ))}
    </>
  );
}

/** The initials of `who`, an email address or a name: the first letters of its first two words ("sam.jansen@…" SJ,
 *  "iPhone (Safari)" IS), or of its one word; "?" without letters. */
export function youInitials(who: string): string {
  const name = who.split("@")[0] ?? who;
  const words = name.split(/[^\p{L}\p{N}]+/u).filter(Boolean);
  return words.slice(0, 2).map((w) => [...w][0] ?? "").join("").toUpperCase() || "?";
}

/** C9, the side menu. `you`: your name or email, at its foot; `ask`: whether the computer can be asked (its earlier chats and
 *  the search); `place`: Settings, when it is open. */
export function SideMenu({ you, ask, onClose, inSettings = false }: { you: string | null; ask: boolean; onClose: () => void; inSettings?: boolean }) {
  const panel = useRef<HTMLDivElement>(null);
  useSheet(panel, onClose);
  const [text, setText] = useState("");
  const [query, setQuery] = useState("");
  useEffect(() => { const t = setTimeout(() => setQuery(text.trim()), PAUSE_MS); return () => clearTimeout(t); }, [text]);
  const recent = useData(() => (ask ? latestEarlier() : Promise.resolve(null)), [ask]);
  const searching = text.trim() !== "";
  return (
    <div className="web-scrim side-scrim" onClick={onClose}>
      <div ref={panel} className="side-menu" role="dialog" aria-modal="true" aria-label="Menu" tabIndex={-1} onClick={(e) => e.stopPropagation()}>
        <form className="menu-search" role="search" onSubmit={(e) => e.preventDefault()}>
          <Icon icon={Search} size={18} />
          <input className="input" type="search" value={text} placeholder="Search chats and cards" aria-label="Search chats and cards"
            enterKeyHint="search" autoComplete="off" onChange={(e) => setText(e.target.value)} />
        </form>
        <div className="menu-body">
          {searching ? (query ? <Found query={query} ask={ask} onGo={onClose} /> : null) : (
            <section className="menu-group" aria-labelledby="menu-earlier">
              <h3 id="menu-earlier" className="menu-head">Earlier chats</h3>
              {recent.error && <p className="menu-note" role="alert">{recent.error}</p>}
              {recent.data && recent.data.length === 0 && <p className="menu-note">No earlier chats yet.</p>}
              {recent.data && recent.data.length > 0 && (
                <ul className="menu-list">
                  {recent.data.map((t) => (
                    <li key={t.id}><a className="menu-row" href={href({ page: "chat", id: t.id })} title={t.title} onClick={onClose}>
                      <span className="menu-row-title">{t.title || "Chat"}</span></a></li>
                  ))}
                </ul>
              )}
              <a className="menu-row menu-all" href={href({ page: "chats" })} onClick={onClose}>All earlier chats</a>
            </section>
          )}
        </div>
        <a className={`menu-you${inSettings ? " on" : ""}`} href={href({ page: "settings" })} aria-current={inSettings ? "page" : undefined} onClick={onClose}>
          <span className="menu-avatar" aria-hidden="true">{youInitials(you ?? "")}</span>
          <span className="menu-you-text"><span className="menu-row-title">{you ?? "You"}</span><span className="menu-row-line">Settings and account</span></span>
          <Icon icon={ChevronRight} size={16} />
        </a>
      </div>
    </div>
  );
}
