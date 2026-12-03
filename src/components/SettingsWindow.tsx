// The Settings window (GA-389), as Claude Desktop's: it opens over the app, centred, with the app dimmed behind it. At its
// top "Settings" and Close, a line under them; at its left its own sidebar (lib/settingsWindow.ts: Usage, Users and
// Settings, each with its items), at its right the open item's content, which scrolls on its own (WindowPane).
// Its addresses are #/usage/<tab>, #/users and #/settings/<tab>; a click on an item puts it in the address, so Back opens
// the item before. Close, Escape and a click on the dimmed app go back to the page under it (App.tsx).
// It sits under the drawers and asks (z-index: app.css), so Add person's drawer shows above it and Escape closes that first.
import { lazy, Suspense, useEffect, useRef, type KeyboardEvent as ReactKeyboardEvent } from "react";
import { X } from "lucide-react";
import { href, type Route } from "../router";
import { itemRoute, WINDOW_GROUPS, windowItem } from "../lib/settingsWindow";

const SettingsPage = lazy(() => import("../pages/SettingsPage").then((m) => ({ default: m.SettingsPage })));
const UsagePage = lazy(() => import("../pages/UsagePage").then((m) => ({ default: m.UsagePage })));
const UsersPage = lazy(() => import("../pages/UsersPage").then((m) => ({ default: m.UsersPage })));

/** What floats above the window and takes Escape first: a drawer, an ask, the command palette, a menu or a picker, a
 *  screenshot shown full size. */
const ABOVE = '.drawer, .ask-scrim, .pal, .pop, .chip-card, .shot-view, [aria-modal="true"]';
const FOCUSABLE = 'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

export function SettingsWindow({ route, onClose }: { route: Route; onClose: () => void }) {
  const win = useRef<HTMLDivElement>(null);
  const close = useRef(onClose);
  close.current = onClose;
  const { page, item } = windowItem(route);

  // The focus moves in when it opens (to the open item's row), and back to where it was when it closes.
  useEffect(() => {
    const was = document.activeElement as HTMLElement | null;
    const el = win.current;
    if (el && !el.contains(document.activeElement)) (el.querySelector<HTMLElement>('.sw-side [aria-current="page"]') ?? el).focus({ preventScroll: true });
    return () => {
      const now = document.activeElement;
      if (was && was !== document.body && was.isConnected && (!now || now === document.body || !now.isConnected)) was.focus({ preventScroll: true });
    };
  }, []);

  // Escape closes it, unless something above it is open (that closes first, with its own Escape) or a control in it took
  // the key (an editor, a field that prevents it). It listens first (capture), before what is above it closes.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented) return;
      if ((e.target as Element | null)?.closest?.(".cm-editor, .xterm")) return;
      if ([...document.querySelectorAll(ABOVE)].some((x) => x !== win.current)) return;
      window.setTimeout(() => { if (!e.defaultPrevented) close.current(); }, 0);
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);

  // Tab and Shift+Tab stay in the window
  const trap = (e: ReactKeyboardEvent) => {
    if (e.key !== "Tab" || !win.current) return;
    const all = [...win.current.querySelectorAll<HTMLElement>(FOCUSABLE)].filter((x) => x.getClientRects().length > 0);
    const first = all[0], last = all[all.length - 1];
    if (!first || !last) return;
    if (e.shiftKey && (document.activeElement === first || document.activeElement === win.current)) { e.preventDefault(); last.focus(); }
    else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
  };

  // a click on the dimmed app closes it; a press that started in the window and ended outside it doesn't
  const downOutside = useRef(false);
  return (
    <div className="sw-scrim" onMouseDown={(e) => { downOutside.current = e.target === e.currentTarget; }}
      onClick={(e) => { if (e.target === e.currentTarget && downOutside.current) onClose(); }}>
      <div ref={win} className="sw" role="dialog" aria-modal="true" aria-labelledby="sw-name" tabIndex={-1} onKeyDown={trap}>
        <header className="sw-top">
          <h2 id="sw-name">Settings</h2>
          <button type="button" className="btn ghost icon-only" aria-label="Close" title="Close (Esc)" onClick={onClose}><X className="icon" /></button>
        </header>
        <div className="sw-split">
          {/* the search field comes at the top of this sidebar, above the groups (GA-392) */}
          <nav className="sw-side" aria-label="Settings">
            {WINDOW_GROUPS.map((g) => {
              const open = g.page === page;
              const here = open && g.items.length === 0;
              return (
                <div key={g.page} className="sw-group">
                  <a className={`nav-item sw-group-row${here ? " on" : open ? " open" : ""}`} aria-current={here ? "page" : undefined}
                    href={href(itemRoute(g.page, g.items[0]?.[0]))}><g.icon className="icon" /><span>{g.label}</span></a>
                  {g.items.map(([k, , label]) => {
                    const on = open && item === k;
                    return <a key={k} className={`nav-item sw-item${on ? " on" : ""}`} aria-current={on ? "page" : undefined} href={href(itemRoute(g.page, k))}><span>{label}</span></a>;
                  })}
                </div>
              );
            })}
          </nav>
          <section className="sw-main" aria-labelledby="sw-item">
            <Suspense fallback={null}>
              {page === "settings" ? <SettingsPage tab={item} /> : page === "usage" ? <UsagePage tab={item} /> : <UsersPage />}
            </Suspense>
          </section>
        </div>
      </div>
    </div>
  );
}
