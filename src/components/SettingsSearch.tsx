// The Settings window's search (GA-392), at the top of its sidebar: a Search field, and while it has text the settings it
// finds (lib/settingsSearch.ts) in place of the groups, each its name with its place under it, faint. Up and Down move
// through them, Enter or a click opens one: its item opens, the setting scrolls into view, its control takes the focus and
// it is highlighted for about 2 seconds. Ctrl+F (Cmd+F) focuses the field and Escape clears it, a second Escape closes the
// window: SettingsWindow.tsx has those keys, through `handle`.
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type ReactNode, type RefObject } from "react";
import { Search } from "lucide-react";
import { go } from "../router";
import { itemRoute, type WindowPage } from "../lib/settingsWindow";
import { drawnEntries, placeText, searchEntries, settingsEntries, type Drawn, type SearchEntry } from "../lib/settingsSearch";
import { isMac } from "../lib/keys";
import { highlight, show } from "../lib/reveal";

/** What the window does with the field: Ctrl+F focuses it; Escape clears it (false when it was empty already). */
export type SearchHandle = { focus: () => void; clear: () => boolean };

/** `main`: the window's content, which the search reads; `children`: the groups, shown while the field is empty. */
export function SettingsSearch({ page, item, main, handle, children }: {
  page: WindowPage; item?: string; main: RefObject<HTMLElement | null>; handle: RefObject<SearchHandle | null>; children: ReactNode;
}) {
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  // counts the changes to the content, so the results follow what it draws
  const [drawnAt, setDrawnAt] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  const typed = useRef(query);
  typed.current = query;
  // the item the content draws: the one on screen, so a page still loading (a transition) isn't read as the next one
  const open = useRef<Drawn>({ page, item });
  useLayoutEffect(() => {
    if (open.current.page === page && open.current.item === item) return;
    open.current = { page, item };
    setDrawnAt((n) => n + 1);
  }, [page, item]);

  handle.current = {
    focus: () => { input.current?.focus(); input.current?.select(); },
    clear: () => {
      if (!typed.current) return false;
      setQuery("");
      setActive(0);
      return true;
    },
  };

  // The content changes (a page draws its settings, a field appears): the results follow while searching, and what it drew
  // is remembered while not (lib/settingsSearch.ts), for when another page is open.
  useEffect(() => {
    const root = main.current;
    if (!root || typeof MutationObserver === "undefined") return;
    let t = 0;
    const seen = new MutationObserver(() => {
      window.clearTimeout(t);
      t = window.setTimeout(() => { if (typed.current.trim()) setDrawnAt((n) => n + 1); else settingsEntries(root, open.current); }, 150);
    });
    seen.observe(root, { childList: true, subtree: true, characterData: true });
    return () => { seen.disconnect(); window.clearTimeout(t); };
  }, [main]);

  const searching = query.trim() !== "";
  // eslint-disable-next-line react-hooks/exhaustive-deps -- drawnAt: the content changed
  const results = useMemo(() => (searching ? searchEntries(query, settingsEntries(main.current, open.current)) : []), [searching, query, drawnAt, main]);
  const on = Math.min(active, Math.max(0, results.length - 1));

  // the active result stays in view as Up and Down move
  useEffect(() => {
    if (searching) document.getElementById(`sw-r-${on}`)?.scrollIntoView?.({ block: "nearest" });
  }, [searching, on]);

  /** Opens the result's item; a setting in it is scrolled into view, focused and highlighted once it is drawn and shown. */
  const choose = (r: SearchEntry, i: number) => {
    setActive(i);
    if (open.current.page !== r.page || open.current.item !== r.item) go(itemRoute(r.page, r.item));
    if (r.kind === "group" || r.kind === "item") return;
    const until = Date.now() + 5000;
    const find = () => {
      const root = main.current, o = open.current;
      if (root && o.page === r.page && o.item === r.item) {
        const hit = [...drawnEntries(root, o).values()].flat().find((x) => x.key === r.key);
        if (hit?.el && !hit.el.closest("[hidden]")) { show(hit.el, hit.focus); highlight(hit.el); return; }
      }
      if (Date.now() < until) requestAnimationFrame(find);
    };
    find();
  };

  const onKey = (e: KeyboardEvent<HTMLInputElement>) => {
    if (!searching || e.nativeEvent.isComposing) return;
    const n = results.length;
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      if (n) setActive((on + (e.key === "ArrowDown" ? 1 : n - 1)) % n);
    } else if (e.key === "Enter") {
      e.preventDefault();
      const r = results[on];
      if (r) choose(r, on);
    }
  };

  return (
    <>
      <div className="sw-search">
        <Search className="icon sm" />
        <input ref={input} className="input" type="text" role="combobox" aria-label="Search settings" placeholder="Search"
          aria-keyshortcuts={isMac() ? "Meta+F" : "Control+F"} aria-autocomplete="list" aria-expanded={searching && results.length > 0}
          aria-controls={searching && results.length ? "sw-results" : undefined} aria-activedescendant={searching && results.length ? `sw-r-${on}` : undefined}
          autoComplete="off" spellCheck={false} value={query} onChange={(e) => { setQuery(e.target.value); setActive(0); }} onKeyDown={onKey} />
      </div>
      {!searching ? children : results.length ? (
        <ul id="sw-results" className="sw-results" role="listbox" aria-label="Settings found">
          {results.map((r, i) => (
            <li key={r.key} id={`sw-r-${i}`} className={`sw-result${i === on ? " on" : ""}`} role="option" aria-selected={i === on}
              onMouseDown={(e) => e.preventDefault()} onMouseMove={() => { if (i !== on) setActive(i); }} onClick={() => choose(r, i)}>
              <span className="sw-r-name">{r.name}</span>
              {r.place.length > 0 && <span className="sw-r-place">{placeText(r)}</span>}
            </li>
          ))}
        </ul>
      ) : <p className="sw-none" role="status">No setting matches “{query.trim()}”</p>}
    </>
  );
}
