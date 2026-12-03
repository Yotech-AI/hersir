// Your name at the very bottom of the sidebar (GA-391), as in Claude Desktop: one row with your avatar, your name and a
// chevron at the right. A click opens a menu just above it, as wide as it: at its top, faint, your name and your email
// when you have one; then Usage, Team, Users and Settings (lib/youMenu.ts), Settings with its shortcut at the right.
// Usage, Users and Settings open the Settings window at that page over the page you were on; Team opens the Team page.
// Escape, a click outside or leaving the window closes it. ↑ and ↓ (Home, End) move in it, Enter chooses, Tab leaves it;
// ↑ or ↓ on the button opens it at its last or first item. The focus goes back to the button, so the Settings window,
// which gives the focus back to where it was when it closes, gives it back to the button too.
import { ChevronsUpDown } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent as ReactKeyboardEvent } from "react";
import { listUsers } from "../api";
import { go, type Route } from "../router";
import { useData } from "../lib/useData";
import { youItems, youOf } from "../lib/youMenu";
import { Avatar } from "./Avatar";

export function YouMenu({ youId }: { youId: string }) {
  const people = useData(() => listUsers().catch(() => []), [], { counts: false });
  const you = youOf(people.data, youId);
  const [open, setOpen] = useState(false);
  // which item takes the focus when it opens: the first (a click, Enter, ↓) or the last (↑)
  const start = useRef<"first" | "last">("first");
  const wrap = useRef<HTMLDivElement>(null);
  const btn = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  const items = () => [...(menu.current?.querySelectorAll<HTMLButtonElement>('[role="menuitem"]') ?? [])];
  const toButton = () => btn.current?.focus({ preventScroll: true });
  const close = () => { setOpen(false); toButton(); };

  useLayoutEffect(() => {
    if (!open) return;
    const all = items();
    (start.current === "last" ? all[all.length - 1] : all[0])?.focus({ preventScroll: true });
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const down = (e: MouseEvent) => {
      if (wrap.current?.contains(e.target as Node)) return;
      setOpen(false);
      // a click on something that takes no focus leaves it on the button, not nowhere
      window.setTimeout(() => { const a = document.activeElement; if (!a || a === document.body) toButton(); }, 0);
    };
    // first (capture), so nothing else takes this Escape
    const key = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopPropagation();
      close();
    };
    const blur = () => setOpen(false);
    window.addEventListener("mousedown", down);
    window.addEventListener("keydown", key, true);
    window.addEventListener("blur", blur);
    return () => { window.removeEventListener("mousedown", down); window.removeEventListener("keydown", key, true); window.removeEventListener("blur", blur); };
  }, [open]); // eslint-disable-line react-hooks/exhaustive-deps

  const choose = (to: Route) => { close(); go(to); };

  const onMenuKey = (e: ReactKeyboardEvent) => {
    if (e.key === "Tab") { toButton(); setOpen(false); return; } // the Tab goes on from the button
    const all = items();
    if (!all.length) return;
    const i = all.indexOf(document.activeElement as HTMLButtonElement);
    const last = all.length - 1;
    const to = e.key === "ArrowDown" ? (i < 0 || i === last ? 0 : i + 1)
      : e.key === "ArrowUp" ? (i <= 0 ? last : i - 1)
      : e.key === "Home" ? 0 : e.key === "End" ? last : null;
    if (to === null) return;
    e.preventDefault();
    all[to]?.focus({ preventScroll: true });
  };

  const onButtonKey = (e: ReactKeyboardEvent) => {
    if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return;
    e.preventDefault();
    start.current = e.key === "ArrowUp" ? "last" : "first";
    setOpen(true);
  };

  return (
    <div className="you-wrap" ref={wrap}>
      {open && (
        <div ref={menu} id="you-menu" className="pop you-menu" role="menu" aria-label={you.name} onKeyDown={onMenuKey}>
          <div className="you-who">
            <span className="ellipsis" title={you.name}>{you.name}</span>
            {you.email && <span className="ellipsis" title={you.email}>{you.email}</span>}
          </div>
          <div className="sep" role="separator" />
          {youItems().map((it) => (
            <button key={it.label} type="button" className="opt" role="menuitem" tabIndex={-1} onClick={() => choose(it.to)}>
              <it.icon className="icon" /><span>{it.label}</span>{it.kbd && <span className="kbd">{it.kbd}</span>}
            </button>
          ))}
        </div>
      )}
      <button ref={btn} type="button" className="nav-item you-btn" aria-haspopup="menu" aria-expanded={open}
        aria-controls={open ? "you-menu" : undefined} aria-label={you.name} title={you.email ? `${you.name}, ${you.email}` : you.name}
        onClick={() => { if (open) close(); else { start.current = "first"; setOpen(true); } }} onKeyDown={onButtonKey}>
        <Avatar name={you.name} /><span className="you-name">{you.name}</span><ChevronsUpDown className="icon" />
      </button>
    </div>
  );
}
